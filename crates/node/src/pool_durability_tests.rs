//! Subprocess crashes exercise the real ledger and transaction path on a private regtest node.
use super::*;
use crate::node::{start, Config, Handle};
use requant_consensus::chain::mine;
use requant_consensus::params::Network;
use std::path::Path;
use std::process::Command;

pub(super) const ALICE: Hash = [1; 32];
pub(super) const BOB: Hash = [2; 32];
pub(super) const TOTAL: u64 = 30_000;

pub(super) fn checkpoint(name: &str, pool: &Pool) {
    if let Some(root) = std::env::var_os("REQUANT_POOL_TEST_DIR") {
        if let Some(tx) = pool.payouts.last().and_then(|p| p.tx.as_ref()) {
            if name == "prepared" || name == "broadcast" {
                std::fs::write(PathBuf::from(root).join(format!("{name}.tx")), tx.encode()).unwrap();
            }
        }
    }
    if std::env::var("REQUANT_POOL_CRASH_AT").as_deref() == Ok(name) {
        std::process::exit(86);
    }
}

pub(super) fn cfg() -> PoolConfig {
    PoolConfig {
        listen: "127.0.0.1:0".parse().unwrap(),
        key: [0x50; 32],
        fee_bp: 100,
        share_bits: 1,
        min_payout: 1,
        payout_every: 1000,
        payout_confirmations: 1,
    }
}
pub(super) fn node(root: &Path) -> Handle {
    start(Config {
        net: Network::regtest(),
        datadir: root.to_path_buf(),
        listen: "127.0.0.1:0".parse().unwrap(),
        rpc: None,
        rpc_token: None,
        rpc_cookie: false,
        reject_dust_outputs: false,
        connect: vec![],
        mine_to: None,
        mine_interval: Duration::from_secs(1),
        threads: 1,
        max_reorg: 100,
        peer_interval: Duration::from_millis(100),
        discover: false,
        explorer: None,
        pool: None,
        auto_update: false,
        release_key: crate::release::RELEASE_KEY,
        notify: Default::default(),
        max_upload: None,
        faucet: None,
    })
    .unwrap()
}
pub(super) fn mine_one(st: &mut State, owner: Hash) {
    let (mut b, seed) = st.new_work(&owner);
    let epoch = st.chain.epoch(&seed);
    b.claim = mine(&st.chain.net, &epoch, &b.header, 0, 100_000).unwrap();
    st.process_block(b, None).unwrap();
}
pub(super) fn stop(h: Handle) {
    h.shutdown();
    std::thread::sleep(Duration::from_millis(600));
}
pub(super) fn temp(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("requant-p1-{tag}-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    root
}
pub(super) fn seed(root: &Path) -> (Handle, Pool) {
    let h = node(root);
    let mut pool = Pool::new(cfg(), root.join("regtest/pool.json"), Network::regtest().chain_id);
    assert!(pool.ledger_fault.is_none());
    {
        let mut st = h.shared.lock().unwrap();
        // Exactly one mature pool coin, so a pending payment must reserve it independently of the mempool.
        for _ in 0..st.chain.net.maturity {
            mine_one(&mut st, pool.owner);
        }
    }
    crate::node::persist(&h.shared);
    pool.balances.insert(ALICE, 10_000);
    pool.balances.insert(BOB, 20_000);
    pool.miners.insert(ALICE, MinerStats::default());
    pool.miners.insert(BOB, MinerStats::default());
    assert!(pool.save());
    (h, pool)
}

#[test]
fn crash_child() {
    let Some(root) = std::env::var_os("REQUANT_POOL_TEST_DIR") else { return };
    let root = PathBuf::from(root);
    let (h, mut pool) = seed(&root);
    let point = std::env::var("REQUANT_POOL_TEST_POINT").unwrap();
    let error = std::env::var("REQUANT_POOL_TEST_MODE").as_deref() == Ok("error");
    std::env::set_var(if error { "REQUANT_POOL_IO_ERROR_AT" } else { "REQUANT_POOL_CRASH_AT" }, &point);
    let mut st = h.shared.lock().unwrap();
    let sent = payout(&mut st, &mut pool);
    if point == "reorg-before-reconcile" {
        assert!(sent);
        let fork = st.chain.tip();
        mine_one(&mut st, pool.owner);
        track_payouts(&mut st, &mut pool);
        assert!(pool.save());
        super::reorg_tests::overtake(&mut st, fork, vec![]);
        checkpoint(&point, &pool);
        panic!("reorganization crash point not reached");
    }
    if point.starts_with("reconcile-") {
        assert!(sent);
        if point == "reconcile-held" {
            let Tx::Transfer { inputs, outputs } = pool.payouts[0].tx.clone().unwrap() else { unreachable!() };
            let amount = outputs.iter().map(|o| o.value).sum::<u64>() - 1_000;
            let mut conflict = Tx::Transfer { inputs, outputs: vec![Output { value: amount, pkh: pool.owner }] };
            let keys = match &conflict {
                Tx::Transfer { inputs, .. } => vec![&pool.key; inputs.len()],
                _ => unreachable!(),
            };
            conflict.sign(&st.chain.net.chain_id, &keys);
            st.mempool = Default::default();
            st.process_tx(conflict, None).unwrap();
        }
        mine_one(&mut st, pool.owner);
        assert!(track_payouts(&mut st, &mut pool));
        checkpoint(&point, &pool);
        panic!("reconciliation crash point not reached");
    }
    if error {
        assert!(!sent && pool.ledger_fault.is_some());
        assert!(st.mempool.is_empty(), "no relay before durable accounting");
        std::env::remove_var("REQUANT_POOL_IO_ERROR_AT");
        assert!(!pool.save(), "fault must remain sticky even if storage later works");
        assert!(!payout(&mut st, &mut pool));
        st.pool = Some(pool);
        assert_eq!(stats(&st).unwrap()["accounting_state"], "paused");
        assert!(miner_stats(&st, &ALICE).unwrap()["balance"].is_null());
        drop(st);
        assert!(getwork(&h.shared, &[]).unwrap_err().contains("paused"));
    } else {
        panic!("crash point not reached");
    }
}

fn recover_case(point: &str, error: bool) {
    let root = temp(&format!("{}-{point}", if error { "error" } else { "crash" }));
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "pool::durability_tests::crash_child", "--nocapture"])
        .env("REQUANT_POOL_TEST_DIR", &root)
        .env("REQUANT_POOL_TEST_POINT", point)
        .env("REQUANT_POOL_TEST_MODE", if error { "error" } else { "crash" })
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(if error { 0 } else { 86 }), "{}", String::from_utf8_lossy(&out.stderr));
    let expected = Tx::decode_exact(&std::fs::read(root.join("prepared.tx")).unwrap()).unwrap();
    let mut pool = Pool::new(cfg(), root.join("regtest/pool.json"), Network::regtest().chain_id);
    assert!(pool.ledger_fault.is_none(), "{:?}", pool.ledger_fault);
    let paid: u64 = pool.miners.values().map(|s| s.paid).sum();
    assert_eq!(paid + pool.balances.values().sum::<u64>(), TOTAL);
    if root.join("broadcast.tx").exists() {
        assert_eq!(pool.payouts.len(), 1, "a sent transaction must already have a durable debit");
        assert_eq!(pool.payouts[0].tx.as_ref().unwrap().encode(), std::fs::read(root.join("broadcast.tx")).unwrap());
    }
    if !pool.payouts.is_empty() {
        assert_eq!(pool.payouts[0].txid, expected.txid());
        assert_eq!(pool.payouts[0].tx.as_ref(), Some(&expected));
    }
    let h = node(&root);
    let id;
    {
        let mut st = h.shared.lock().unwrap();
        // Either retry a committed transaction or construct the first payment from the old intact ledger.
        track_payouts(&mut st, &mut pool);
        payout(&mut st, &mut pool);
        assert_eq!(pool.payouts.len(), 1);
        id = pool.payouts[0].txid;
        assert!(st.mempool.contains(&id));
        assert_eq!(pool.balances.values().sum::<u64>(), 0);
        assert_eq!(pool.miners.values().map(|s| s.paid).sum::<u64>(), TOTAL);
        st.mempool = Default::default();
        assert!(!payout(&mut st, &mut pool));
        track_payouts(&mut st, &mut pool);
        assert!(st.mempool.contains(&id));
        mine_one(&mut st, pool.owner);
        assert!(st.index.locate(&id).is_some());
        assert!(track_payouts(&mut st, &mut pool));
        assert_eq!(pool.payouts[0].status, "confirmed");
        for (owner, amount) in [(ALICE, 10_000), (BOB, 20_000)] {
            assert_eq!(st.chain.coins_of(&owner).iter().map(|(_, c)| c.output.value).sum::<u64>(), amount);
        }
        assert!(pool.save());
    }
    drop(pool);
    stop(h);
    let h = node(&root);
    let mut pool = Pool::new(cfg(), root.join("regtest/pool.json"), Network::regtest().chain_id);
    assert!(pool.ledger_fault.is_none());
    assert_eq!(pool.payouts.len(), 1);
    assert_eq!(pool.payouts[0].txid, id);
    assert!(!payout(&mut h.shared.lock().unwrap(), &mut pool));
    assert_eq!(pool.miners.values().map(|s| s.paid).sum::<u64>(), TOTAL);
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn crash_boundaries_keep_one_payment() {
    for point in [
        "prepared",
        "before_write",
        "after_write",
        "after_file_sync",
        "after_rename",
        "after_directory_sync",
        "durable",
        "broadcast",
    ] {
        recover_case(point, false);
    }
}
#[test]
fn write_failures_pause_before_relay_and_recover() {
    for point in ["before_write", "after_write", "after_file_sync", "after_rename", "after_directory_sync"] {
        recover_case(point, true);
    }
}
#[test]
fn pending_inputs_stay_reserved_without_mempool() {
    let root = temp("reserved");
    let (h, mut pool) = seed(&root);
    {
        let mut st = h.shared.lock().unwrap();
        assert!(payout(&mut st, &mut pool));
        let id = pool.payouts[0].txid;
        st.mempool = Default::default();
        pool.balances.insert(ALICE, 5_000);
        assert!(pool.save());
        assert!(!payout(&mut st, &mut pool), "pending input is not available even without a mempool entry");
        assert_eq!(pool.payouts.len(), 1);
        assert_eq!(pool.balances[&ALICE], 5_000);
        track_payouts(&mut st, &mut pool);
        assert!(st.mempool.contains(&id));
    }
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn malformed_ledgers_pause_and_are_preserved() {
    let root = temp("corrupt");
    let path = root.join("pool.json");
    let mut pool = Pool::new(cfg(), path.clone(), Network::regtest().chain_id);
    pool.miners.insert(ALICE, MinerStats::default());
    pool.balances.insert(ALICE, 12_345);
    assert!(pool.save());
    let good = std::fs::read(&path).unwrap();
    let legacy = pool.state_json();
    drop(pool);
    let mut missing = legacy.clone();
    missing.as_object_mut().unwrap().remove("balances");
    let mut unknown = legacy.clone();
    unknown["miners"][hex(&ALICE)][3] = json!(1);
    let mut changed: Value = serde_json::from_slice(&good).unwrap();
    changed["balances"][hex(&ALICE)] = json!(1);
    let dup = format!("{{\"balances\":{{}},{}", &legacy.to_string()[1..]);
    for (n, bytes) in [
        b"{".to_vec(),
        b"{}".to_vec(),
        missing.to_string().into_bytes(),
        unknown.to_string().into_bytes(),
        changed.to_string().into_bytes(),
        dup.into_bytes(),
    ]
    .into_iter()
    .enumerate()
    {
        let dir = root.join(n.to_string());
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("pool.json");
        std::fs::write(&path, &bytes).unwrap();
        let mut bad = Pool::new(cfg(), path.clone(), Network::regtest().chain_id);
        assert!(bad.ledger_fault.is_some(), "accepted corrupt case {n}");
        assert!(!bad.save());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    let mut other = cfg();
    other.key = [8; 32];
    assert!(Pool::new(other, path.clone(), Network::regtest().chain_id).ledger_fault.is_some());
    std::fs::remove_file(&path).unwrap();
    assert!(
        Pool::new(cfg(), path.clone(), Network::regtest().chain_id).ledger_fault.is_some(),
        "missing initialized ledger cannot reset balances"
    );
    // Valid pre-migration state remains readable and is upgraded only after validation.
    std::fs::remove_file(path.with_extension("initialized")).unwrap();
    std::fs::write(&path, legacy.to_string()).unwrap();
    let upgraded = Pool::new(cfg(), path.clone(), Network::regtest().chain_id);
    assert!(upgraded.ledger_fault.is_none());
    assert_eq!(upgraded.balances[&ALICE], 12_345);
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap()["format_version"], 2);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_second_writer_cannot_reset_accounting() {
    let root = temp("lock");
    let path = root.join("pool.json");
    let mut first = Pool::new(cfg(), path.clone(), Network::regtest().chain_id);
    assert!(first.ledger_fault.is_none());
    let mut second = Pool::new(cfg(), path.clone(), Network::regtest().chain_id);
    assert!(second.ledger_fault.is_some());
    assert!(!second.save());
    first.balances.insert(ALICE, 12_345);
    first.miners.insert(ALICE, MinerStats::default());
    assert!(first.save());
    drop(second);
    drop(first);
    let recovered = Pool::new(cfg(), path, Network::regtest().chain_id);
    assert!(recovered.ledger_fault.is_none());
    assert_eq!(recovered.balances[&ALICE], 12_345);
    drop(recovered);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn corrupted_signed_outboxes_are_not_replayed() {
    let root = temp("outbox");
    let (h, mut pool) = seed(&root);
    assert!(payout(&mut h.shared.lock().unwrap(), &mut pool));
    let good = pool.state_json();
    for k in 0..8 {
        let mut v = good.clone();
        match k {
            0 => v["payouts"][0][6] = Value::Null,
            1 => v["payouts"][0][0] = json!(hex(&[9; 32])),
            2 => v["payouts"][0][4] = json!("unknown"),
            3 => v["payouts"][0][2] = json!(TOTAL + 1),
            4 => {
                let p = v["payouts"][0].clone();
                v["payouts"].as_array_mut().unwrap().push(p);
            }
            5 => v["payouts"][0][6] = json!("00"),
            6 | 7 => {
                let mut tx = pool.payouts[0].tx.clone().unwrap();
                if k == 6 {
                    let Tx::Transfer { inputs, .. } = &mut tx else { unreachable!() };
                    inputs[0].sig[0] ^= 1;
                } else {
                    let Tx::Transfer { inputs, .. } = &tx else { unreachable!() };
                    let keys = vec![&pool.key; inputs.len()];
                    tx.sign(&[99; 32], &keys);
                }
                assert_eq!(tx.txid(), pool.payouts[0].txid, "txid alone does not validate the witness");
                v["payouts"][0][6] = json!(hex(&tx.encode()));
            }
            _ => unreachable!(),
        }
        let dir = root.join(k.to_string());
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("pool.json");
        let bytes = v.to_string();
        std::fs::write(&path, &bytes).unwrap();
        let bad = Pool::new(cfg(), path.clone(), Network::regtest().chain_id);
        assert!(bad.ledger_fault.is_some(), "accepted corrupt outbox {k}");
        assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
    }
    let path = root.join("regtest/pool.json");
    drop(pool);
    let wrong_network = Pool::new(cfg(), path, [99; 32]);
    assert!(wrong_network.ledger_fault.is_some());
    drop(wrong_network);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn reconciliation_crash_keeps_debit_for_confirmed_or_held() {
    for held in [false, true] {
        let point = if held { "reconcile-held" } else { "reconcile-confirmed" };
        let root = temp(point);
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "pool::durability_tests::crash_child", "--nocapture"])
            .env("REQUANT_POOL_TEST_DIR", &root)
            .env("REQUANT_POOL_TEST_POINT", point)
            .env("REQUANT_POOL_TEST_MODE", "crash")
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(86), "{}", String::from_utf8_lossy(&child.stderr));
        for _ in 0..2 {
            let h = node(&root);
            let mut pool = Pool::new(cfg(), root.join("regtest/pool.json"), Network::regtest().chain_id);
            assert!(pool.ledger_fault.is_none());
            {
                let mut st = h.shared.lock().unwrap();
                track_payouts(&mut st, &mut pool);
                assert_eq!(pool.payouts.len(), 1);
                assert_eq!(pool.payouts[0].status, if held { "held" } else { "confirmed" });
                assert_eq!(pool.miners.values().map(|s| s.paid).sum::<u64>(), TOTAL);
                assert_eq!(pool.balances.values().sum::<u64>(), 0);
                assert!(st.mempool.is_empty());
                assert!(!track_payouts(&mut st, &mut pool));
                assert!(pool.save());
            }
            drop(pool);
            stop(h);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
