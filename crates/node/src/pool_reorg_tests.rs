//! Real alternative regtest branches exercise payout inclusion, conflicts and restart recovery.
use super::durability_tests::{cfg, mine_one, node, seed, stop, temp, ALICE, BOB, TOTAL};
use super::*;

fn mine_on(st: &mut State, parent: Hash, owner: Hash, txs: Vec<Tx>) -> Hash {
    let height = st.chain.block(&parent).unwrap().header.height + 1;
    let time = st.chain.net.genesis_time + st.chain.net.spacing as u64 * height;
    let mut b = st.chain.template_on(&parent, &owner, txs, time);
    let seed = st.chain.epoch_seed(&parent, b.header.height);
    let epoch = st.chain.epoch(&seed);
    b.claim = requant_consensus::chain::mine(&st.chain.net, &epoch, &b.header, 0, 100_000).unwrap();
    let id = b.id(&st.chain.net);
    st.process_block(b, None).unwrap();
    id
}
pub(super) fn overtake(st: &mut State, mut parent: Hash, first: Vec<Tx>) -> Hash {
    let old_height = st.chain.height();
    parent = mine_on(st, parent, [0x77; 32], first);
    for _ in 0..100 {
        if st.chain.tip() == parent && st.chain.height() > old_height {
            return parent;
        }
        parent = mine_on(st, parent, [0x77; 32], vec![]);
    }
    panic!("alternate chain did not overtake");
}
fn conserved(pool: &Pool) {
    assert!(pool.ledger_fault.is_none(), "{:?}", pool.ledger_fault);
    assert_eq!(pool.payouts.len(), 1);
    assert_eq!(pool.balances.values().sum::<u64>(), 0);
    assert_eq!(pool.miners.values().map(|m| m.paid).sum::<u64>(), TOTAL);
}
fn recipients(st: &State) {
    for (owner, amount) in [(ALICE, 10_000), (BOB, 20_000)] {
        assert_eq!(st.chain.coins_of(&owner).iter().map(|(_, c)| c.output.value).sum::<u64>(), amount);
    }
}

#[test]
fn shallow_and_confirmed_reorg_replay_exact_payment_after_restart() {
    for depth in [1, 3] {
        let root = temp(&format!("p2-reorg-{depth}"));
        let (h, mut pool) = seed(&root);
        pool.cfg.payout_confirmations = 3;
        let bytes;
        {
            let mut st = h.shared.lock().unwrap();
            let fork = st.chain.tip();
            assert!(payout(&mut st, &mut pool));
            bytes = pool.payouts[0].tx.as_ref().unwrap().encode();
            for i in 1..=depth {
                mine_one(&mut st, pool.owner);
                track_payouts(&mut st, &mut pool);
                assert_eq!(payout_confirmations(&st, &pool.payouts[0].txid), i);
                assert_eq!(pool.payouts[0].status, if i < 3 { "confirming" } else { "confirmed" });
            }
            assert!(pool.save());
            overtake(&mut st, fork, vec![]);
            let id = pool.payouts[0].txid;
            assert!(st.index.locate(&id).is_none());
            assert_eq!(payout_confirmations(&st, &id), 0);
            // RPC derives current status even before the maintenance loop catches up.
            st.pool = Some(pool);
            let report = stats(&st).unwrap();
            assert_eq!(report["payouts"][0]["status"], "pending");
            assert_eq!(report["payouts"][0]["confirmations"], 0);
            assert_eq!(report["payout_confirmations_required"], 3);
            pool = st.pool.take().unwrap();
            st.mempool = Default::default();
            // Keep the old persisted confirmed/confirming status to test startup reconciliation.
        }
        drop(pool);
        stop(h);
        let h = node(&root);
        let mut config = cfg();
        config.payout_confirmations = 3;
        let mut pool =
            Pool::new(config, root.join("regtest/pool.json"), requant_consensus::params::Network::regtest().chain_id);
        {
            let mut st = h.shared.lock().unwrap();
            assert!(!payout(&mut st, &mut pool), "no new debit when retrying old payment");
            conserved(&pool);
            assert_eq!(pool.payouts[0].status, "pending");
            assert_eq!(pool.payouts[0].tx.as_ref().unwrap().encode(), bytes);
            assert!(st.mempool.contains(&pool.payouts[0].txid));
            for _ in 0..3 {
                mine_one(&mut st, pool.owner);
            }
            track_payouts(&mut st, &mut pool);
            assert_eq!(pool.payouts[0].status, "confirmed");
            recipients(&st);
            conserved(&pool);
            assert!(pool.save());
        }
        drop(pool);
        stop(h);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn conflicting_branch_holds_debt_and_old_payment_can_return() {
    let root = temp("p2-conflict");
    let (h, mut pool) = seed(&root);
    let old_tip;
    {
        let mut st = h.shared.lock().unwrap();
        let fork = st.chain.tip();
        assert!(payout(&mut st, &mut pool));
        let Tx::Transfer { inputs, outputs } = pool.payouts[0].tx.clone().unwrap() else { unreachable!() };
        let amount = outputs.iter().map(|o| o.value).sum::<u64>() - 1_000;
        let mut conflict = Tx::Transfer { inputs, outputs: vec![Output { value: amount, pkh: pool.owner }] };
        let Tx::Transfer { inputs, .. } = &conflict else { unreachable!() };
        conflict.sign(&st.chain.net.chain_id, &vec![&pool.key; inputs.len()]);
        mine_one(&mut st, pool.owner);
        old_tip = st.chain.tip();
        track_payouts(&mut st, &mut pool);
        assert_eq!(pool.payouts[0].status, "confirmed");
        assert!(pool.save());
        overtake(&mut st, fork, vec![conflict]);
        assert!(track_payouts(&mut st, &mut pool));
        assert_eq!(pool.payouts[0].status, "held");
        conserved(&pool);
        assert!(!payout(&mut st, &mut pool));
        assert!(pool.save());
    }
    drop(pool);
    stop(h);
    let h = node(&root);
    let mut pool =
        Pool::new(cfg(), root.join("regtest/pool.json"), requant_consensus::params::Network::regtest().chain_id);
    {
        let mut st = h.shared.lock().unwrap();
        assert!(!payout(&mut st, &mut pool));
        conserved(&pool);
        assert_eq!(pool.payouts[0].status, "held");
        assert!(st.mempool.is_empty());
        overtake(&mut st, old_tip, vec![]);
        assert!(track_payouts(&mut st, &mut pool));
        assert_eq!(pool.payouts[0].status, "confirmed");
        conserved(&pool);
        recipients(&st);
        assert!(!payout(&mut st, &mut pool));
        assert!(pool.save());
    }
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_funding_block_does_not_refund_and_resumes_when_it_returns() {
    let root = temp("p2-funding");
    let (h, mut pool) = seed(&root);
    {
        let mut st = h.shared.lock().unwrap();
        let funding_tip = st.chain.tip();
        assert!(payout(&mut st, &mut pool));
        let genesis = st.chain.active_id(0).unwrap();
        overtake(&mut st, genesis, vec![]);
        assert!(track_payouts(&mut st, &mut pool));
        assert_eq!(pool.payouts[0].status, "held");
        conserved(&pool);
        assert!(!payout(&mut st, &mut pool));
        assert!(pool.save());
        overtake(&mut st, funding_tip, vec![]);
        assert!(track_payouts(&mut st, &mut pool));
        assert_eq!(pool.payouts[0].status, "pending");
        assert!(st.mempool.contains(&pool.payouts[0].txid));
        mine_one(&mut st, pool.owner);
        track_payouts(&mut st, &mut pool);
        recipients(&st);
        conserved(&pool);
        assert!(pool.save());
    }
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

fn legacy(mut v: Value, pool: &Pool) -> Value {
    v["format_version"] = json!(1);
    v["owner"] = json!(hex(&pool.owner));
    v["chain_id"] = json!(hex(&pool.chain_id));
    v["checksum"] = json!(hex(&tnet::sha256::sha256(v.to_string().as_bytes())));
    v
}

#[test]
fn legacy_confirmed_recovers_bytes_but_missing_or_returned_requires_reconciliation() {
    let root = temp("p2-legacy");
    let (h, mut pool) = seed(&root);
    let fork;
    {
        let mut st = h.shared.lock().unwrap();
        fork = st.chain.tip();
        assert!(payout(&mut st, &mut pool));
        mine_one(&mut st, pool.owner);
        track_payouts(&mut st, &mut pool);
    }
    let exact = pool.payouts[0].tx.as_ref().unwrap().encode();
    let mut old = pool.state_json();
    old["payouts"][0][6] = Value::Null;
    let old = legacy(old, &pool);
    let mut returned = pool.state_json();
    returned["payouts"][0][4] = json!("returned");
    returned["payouts"][0][6] = Value::Null;
    returned["miners"][hex(&ALICE)][3] = json!(0);
    returned["miners"][hex(&BOB)][3] = json!(0);
    returned["balances"] = json!({hex(&ALICE): 10_000, hex(&BOB): 20_000});
    let returned = legacy(returned, &pool);
    let path = root.join("regtest/pool.json");
    drop(pool);
    std::fs::write(&path, old.to_string()).unwrap();
    let mut pool = Pool::new(cfg(), path.clone(), requant_consensus::params::Network::regtest().chain_id);
    assert_eq!(pool.payouts[0].status, "legacy_confirmed");
    {
        let mut st = h.shared.lock().unwrap();
        assert!(!payout(&mut st, &mut pool));
        conserved(&pool);
        assert_eq!(pool.payouts[0].tx.as_ref().unwrap().encode(), exact);
        overtake(&mut st, fork, vec![]);
    }
    drop(pool);
    std::fs::write(&path, old.to_string()).unwrap();
    let mut pool = Pool::new(cfg(), path.clone(), requant_consensus::params::Network::regtest().chain_id);
    assert!(!payout(&mut h.shared.lock().unwrap(), &mut pool));
    assert!(pool.ledger_fault.is_some(), "absent legacy transaction must stop new payments");
    drop(pool);
    std::fs::write(&path, returned.to_string()).unwrap();
    let pool = Pool::new(cfg(), path.clone(), requant_consensus::params::Network::regtest().chain_id);
    assert!(pool.ledger_fault.is_some());
    assert_eq!(std::fs::read_to_string(path).unwrap(), returned.to_string());
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn stale_index_and_zero_confirmation_policy_cannot_authorize_payment() {
    let root = temp("p2-index");
    let (h, mut pool) = seed(&root);
    {
        let mut st = h.shared.lock().unwrap();
        st.index = Default::default();
        assert!(!payout(&mut st, &mut pool));
        assert!(pool.ledger_fault.is_some());
        assert_eq!(pool.balances.values().sum::<u64>(), TOTAL);
        assert!(pool.payouts.is_empty());
    }
    drop(pool);
    stop(h);
    let mut config = cfg();
    config.payout_confirmations = 0;
    let pool = Pool::new(config, root.join("invalid.json"), requant_consensus::params::Network::regtest().chain_id);
    assert!(pool.ledger_fault.is_some());
    assert!(!root.join("invalid.json").exists());
    drop(pool);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn chained_payouts_wait_for_the_same_parent_after_reorg() {
    let root = temp("p2-chained");
    let h = node(&root);
    let mut pool =
        Pool::new(cfg(), root.join("regtest/pool.json"), requant_consensus::params::Network::regtest().chain_id);
    {
        let mut st = h.shared.lock().unwrap();
        let genesis = st.chain.tip();
        let first = mine_on(&mut st, genesis, pool.owner, vec![]);
        let fork = mine_on(&mut st, first, [0x77; 32], vec![]);
        pool.balances.insert(ALICE, 10_000);
        pool.balances.insert(BOB, 20_000);
        pool.miners.insert(ALICE, MinerStats::default());
        pool.miners.insert(BOB, MinerStats::default());
        assert!(pool.save());
        assert!(payout(&mut st, &mut pool));
        let parent = pool.payouts[0].txid;
        mine_on(&mut st, fork, [0x77; 32], vec![pool.payouts[0].tx.clone().unwrap()]);
        track_payouts(&mut st, &mut pool);
        pool.balances.insert(ALICE, 5_000);
        assert!(pool.save());
        assert!(payout(&mut st, &mut pool));
        let child = pool.payouts[1].txid;
        let Tx::Transfer { inputs, .. } = pool.payouts[1].tx.as_ref().unwrap() else { unreachable!() };
        assert!(inputs.iter().any(|i| i.prev.txid == parent));
        overtake(&mut st, fork, vec![]);
        st.mempool = Default::default();
        track_payouts(&mut st, &mut pool);
        assert_eq!(pool.payouts[0].status, "pending");
        assert_eq!(pool.payouts[1].status, "held");
        assert!(!payout(&mut st, &mut pool));
        assert!(st.mempool.contains(&parent));
        assert!(!st.mempool.contains(&child));
        mine_one(&mut st, pool.owner);
        track_payouts(&mut st, &mut pool);
        assert!(st.mempool.contains(&child));
        mine_one(&mut st, pool.owner);
        track_payouts(&mut st, &mut pool);
        assert_eq!(pool.payouts.len(), 2);
        assert!(pool.payouts.iter().all(|p| p.status == "confirmed"));
        assert_eq!(pool.miners.values().map(|m| m.paid).sum::<u64>(), TOTAL + 5_000);
        assert_eq!(pool.balances.values().sum::<u64>(), 0);
        for (owner, amount) in [(ALICE, 15_000), (BOB, 20_000)] {
            assert_eq!(st.chain.coins_of(&owner).iter().map(|(_, c)| c.output.value).sum::<u64>(), amount);
        }
        assert!(pool.save());
    }
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn crash_after_reorg_before_ledger_reconciliation_replays_once() {
    let root = temp("p2-crash");
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "pool::durability_tests::crash_child", "--nocapture"])
        .env("REQUANT_POOL_TEST_DIR", &root)
        .env("REQUANT_POOL_TEST_POINT", "reorg-before-reconcile")
        .env("REQUANT_POOL_TEST_MODE", "crash")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(86), "{}", String::from_utf8_lossy(&out.stderr));
    let h = node(&root);
    let mut pool =
        Pool::new(cfg(), root.join("regtest/pool.json"), requant_consensus::params::Network::regtest().chain_id);
    assert_eq!(pool.payouts[0].status, "confirmed", "persisted status is deliberately stale");
    {
        let mut st = h.shared.lock().unwrap();
        assert!(!payout(&mut st, &mut pool));
        assert_eq!(pool.payouts[0].status, "pending");
        assert_eq!(pool.payouts[0].tx.as_ref().unwrap().encode(), std::fs::read(root.join("broadcast.tx")).unwrap());
        conserved(&pool);
        mine_one(&mut st, pool.owner);
        track_payouts(&mut st, &mut pool);
        recipients(&st);
        conserved(&pool);
        assert!(pool.save());
    }
    drop(pool);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}
