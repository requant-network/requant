//! Real loopback nodes: activation, a shorter/heavier fork, persisted mempool and cache/replay.
//! No public testnet peers, funds or signing keys are used.
use ed25519_dalek::SigningKey as EdKey;
use ml_dsa::{MlDsa44, SigningKey};
use requant_consensus::{
    chain::mine,
    params::Network,
    pqc, snova,
    tx::{pkh, Hash, Input, OutPoint, Output, Tx},
};
use requant_node::node::{persist, start, Config, Handle, State};
use std::{path::Path, time::Duration};

const ACTIVATION: u64 = 8;
const FEE: u64 = 100_000;

enum Key {
    MlDsa(SigningKey<MlDsa44>),
    Snova(snova::Key),
}
impl Key {
    fn owner(&self) -> Hash {
        match self {
            Self::MlDsa(k) => pqc::key_owner(k),
            Self::Snova(k) => k.owner(),
        }
    }
    fn payment(&self, net: &Network, op: OutPoint, value: u64, recipient: Hash) -> Tx {
        let input = match self {
            Self::MlDsa(k) => pqc::input(op, k),
            Self::Snova(k) => k.input(op),
        };
        let mut tx = Tx::Transfer { inputs: vec![input], outputs: vec![Output { value: value - FEE, pkh: recipient }] };
        match self {
            Self::MlDsa(k) => pqc::sign_on(net, &mut tx, 0, k).unwrap(),
            Self::Snova(k) => k.sign(net, &mut tx, 0).unwrap(),
        }
        assert!(tx.encode().len() as u64 <= FEE);
        tx
    }
}
fn other_key() -> EdKey {
    EdKey::from_bytes(&[19; 32])
}
fn other() -> Hash {
    pkh(&other_key().verifying_key().to_bytes())
}
fn node(root: &Path, net: &Network) -> Handle {
    start(Config {
        net: net.clone(),
        datadir: root.to_path_buf(),
        listen: "127.0.0.1:0".parse().unwrap(),
        rpc: None,
        rpc_token: None,
        rpc_cookie: false,
        reject_dust_outputs: false,
        connect: vec![],
        mine_to: None,
        mine_interval: Duration::from_secs(1),
        threads: 2,
        max_reorg: 100,
        peer_interval: Duration::from_millis(100),
        discover: false,
        explorer: None,
        pool: None,
        auto_update: false,
        release_key: requant_node::release::RELEASE_KEY,
        notify: Default::default(),
        max_upload: None,
        faucet: None,
    })
    .unwrap()
}
fn stop(h: Handle) {
    h.shutdown();
    std::thread::sleep(Duration::from_millis(600));
    drop(h);
}
fn mine_on(st: &mut State, parent: Hash, owner: Hash, time: u64, txs: Vec<Tx>) -> Hash {
    let fees = FEE * txs.len() as u64;
    let mut b = st.chain.template_with_fees(&parent, &owner, txs, fees, time);
    let seed = st.chain.epoch_seed(&parent, b.header.height);
    let epoch = st.chain.epoch(&seed);
    b.claim = mine(&st.chain.net, &epoch, &b.header, 0, 100_000).unwrap();
    let id = b.id(&st.chain.net);
    st.process_block(b, None).unwrap();
    id
}
fn extend(st: &mut State, owner: Hash, txs: Vec<Tx>) -> Hash {
    let parent = st.chain.tip();
    let time = st.chain.block(&parent).unwrap().header.time + 60;
    mine_on(st, parent, owner, time, txs)
}
fn coin(st: &State, block: Hash) -> (OutPoint, u64) {
    let b = st.chain.block(&block).unwrap();
    (OutPoint { txid: b.txs[0].txid(), vout: 0 }, b.txs[0].outputs()[0].value)
}
fn legacy(st: &State, block: Hash) -> Tx {
    let (op, value) = coin(st, block);
    let mut tx =
        Tx::Transfer { inputs: vec![Input::new(op)], outputs: vec![Output { value: value - FEE, pkh: [22; 32] }] };
    tx.sign(&st.chain.net.chain_id, &[&other_key()]);
    tx
}
type View = (u64, Hash, (u64, usize, Hash), usize);
fn view(h: &Handle) -> View {
    let st = h.shared.lock().unwrap();
    (st.chain.height(), st.chain.tip(), st.chain.utxo_audit(), st.index.tx_count())
}

/// Reconstruct the preceding on-disk cache layout, including its valid checksum.
fn legacy_snapshot(bytes: &[u8]) -> Vec<u8> {
    assert_eq!(&bytes[..8], b"RQSNAP02");
    let chain_len = u64::from_le_bytes(bytes[20..28].try_into().unwrap()) as usize;
    let chain = &bytes[28..28 + chain_len];
    assert_eq!(&chain[..8], b"RQCHAIN2");
    let mut old = b"RQSNAP01".to_vec();
    old.extend_from_slice(&bytes[8..20]);
    old.extend_from_slice(&((chain_len - 40) as u64).to_le_bytes());
    old.extend_from_slice(&chain[8..40]); // old chain ID, then its entry count
    old.extend_from_slice(&chain[72..]);
    old.extend_from_slice(&bytes[28 + chain_len..bytes.len() - 32]);
    old.extend_from_slice(&tnet::sha256::sha256(&old));
    old
}

fn exercise(is_snova: bool) {
    let label = if is_snova { "snova" } else { "ml-dsa" };
    let root = std::env::temp_dir().join(format!(
        "requant-m1-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    let mut net = Network::regtest();
    // Tiny private work parameters with the supported signing domain; loopback, discovery off.
    net.chain_id = Network::test().chain_id;
    net.half_life = 60;
    if is_snova {
        net.snova_height = Some(ACTIVATION);
    } else {
        net.ml_dsa_height = Some(ACTIVATION);
    }
    let key = if is_snova {
        Key::Snova(snova::Key::from_seed(&[21; 32]).unwrap())
    } else {
        Key::MlDsa(pqc::key_from_seed(&[11; 32]))
    };
    let h = node(&root, &net);
    let (first, second, common, old_third, payment, waiting, old_legacy);
    {
        let mut st = h.shared.lock().unwrap();
        let one = extend(&mut st, key.owner(), vec![]);
        common = extend(&mut st, key.owner(), vec![]);
        first = coin(&st, one);
        second = coin(&st, common);
        payment = key.payment(&net, first.0, first.1, [51; 32]);
        waiting = key.payment(&net, second.0, second.1, [52; 32]);
        old_third = extend(&mut st, other(), vec![]);
        assert!(st.process_tx(payment.clone(), None).is_err());
    }
    persist(&h.shared);
    let snapshot = root.join("regtest/chainstate.bin");
    let early_snapshot = std::fs::read(&snapshot).unwrap();
    let fork_third;
    {
        let mut st = h.shared.lock().unwrap();
        while st.chain.height() < ACTIVATION - 2 {
            extend(&mut st, other(), vec![]);
        }
        assert!(st.process_tx(payment.clone(), None).is_err());
        old_legacy = legacy(&st, old_third);
        st.process_tx(old_legacy.clone(), None).unwrap();
        extend(&mut st, other(), vec![old_legacy.clone()]); // H-1: legacy spending remains valid.
        st.process_tx(payment.clone(), None).unwrap();
        st.process_tx(waiting.clone(), None).unwrap();
        extend(&mut st, other(), vec![payment.clone()]); // H: first PQC spend confirmed.
        extend(&mut st, other(), vec![]);
        assert!(st.index.locate(&payment.txid()).is_some());
        assert!(st.mempool.contains(&waiting.txid()));
        // A shorter fork can have more work. This actually rolls the tip below activation,
        // rather than mutating the network parameters or faking a height in a mock.
        let time = st.chain.block(&common).unwrap().header.time;
        fork_third = mine_on(&mut st, common, other(), time + 1, vec![]);
        let fourth = mine_on(&mut st, fork_third, other(), time + 2, vec![]);
        let fifth = mine_on(&mut st, fourth, other(), time + 3, vec![]);
        let sixth = mine_on(&mut st, fifth, other(), time + 63, vec![]);
        assert_eq!((st.chain.tip(), st.chain.height()), (sixth, ACTIVATION - 2));
        assert!(st.chain.coin(&first.0).is_some() && st.chain.coin(&second.0).is_some());
        assert!(st.index.locate(&payment.txid()).is_none());
        assert!(
            !st.mempool.contains(&payment.txid()) && !st.mempool.contains(&waiting.txid()),
            "pending and disconnected PQC spends must not survive below activation"
        );
        // The identical height-3 coinbase exists on both forks; its legacy spend remains valid.
        assert!(st.mempool.contains(&old_legacy.txid()));
        assert!(st.process_tx(payment.clone(), None).is_err());
    }
    stop(h);
    let h = node(&root, &net);
    {
        let mut st = h.shared.lock().unwrap();
        assert_eq!(st.restored, Some(ACTIVATION - 2));
        assert!(!st.mempool.contains(&payment.txid()) && !st.mempool.contains(&waiting.txid()));
        assert!(st.mempool.contains(&old_legacy.txid()));
        assert!(st.process_tx(waiting.clone(), None).is_err());
        extend(&mut st, other(), vec![old_legacy.clone()]); // Next candidate is H again.
        st.process_tx(payment.clone(), None).unwrap();
        st.process_tx(waiting.clone(), None).unwrap();
    }
    stop(h);
    let h = node(&root, &net);
    {
        let mut st = h.shared.lock().unwrap();
        assert_eq!(st.restored, Some(ACTIVATION - 1));
        assert!(st.mempool.contains(&payment.txid()) && st.mempool.contains(&waiting.txid()));
        extend(&mut st, other(), vec![payment.clone()]);
        let legacy_after = legacy(&st, st.chain.active_id(4).unwrap());
        st.process_tx(legacy_after.clone(), None).unwrap();
        extend(&mut st, other(), vec![waiting.clone(), legacy_after]); // H+1.
        assert_eq!(st.chain.coins_of(&[51; 32])[0].1.output.value, first.1 - FEE);
        assert_eq!(st.chain.coins_of(&[52; 32])[0].1.output.value, second.1 - FEE);
        assert!(st.chain.coin(&first.0).is_none() && st.chain.coin(&second.0).is_none());
        assert!(st.mempool.is_empty());
    }
    let expected = view(&h);
    stop(h);
    let h = node(&root, &net);
    assert_eq!(h.shared.lock().unwrap().restored, Some(ACTIVATION + 1));
    assert_eq!(view(&h), expected);
    stop(h);
    // Cached pre-activation prefix + tail replay reproduces the same post-reorg state.
    std::fs::write(&snapshot, early_snapshot).unwrap();
    let h = node(&root, &net);
    assert_eq!(h.shared.lock().unwrap().restored, Some(3));
    assert_eq!(view(&h), expected);
    stop(h);
    let old_format = legacy_snapshot(&std::fs::read(&snapshot).unwrap());
    std::fs::write(&snapshot, old_format).unwrap();
    let h = node(&root, &net);
    assert_eq!(h.shared.lock().unwrap().restored, None);
    assert_eq!(view(&h), expected);
    stop(h);
    // Different rules must replay, not trust cached valid/invalid decisions in either direction.
    let mut disabled = net.clone();
    disabled.ml_dsa_height = None;
    disabled.snova_height = None;
    let h = node(&root, &disabled);
    {
        let st = h.shared.lock().unwrap();
        assert_eq!(st.restored, None);
        assert_eq!(st.chain.height(), ACTIVATION - 1);
        assert!(st.chain.coin(&first.0).is_some() && st.chain.coin(&second.0).is_some());
        assert!(st.index.locate(&payment.txid()).is_none());
    }
    stop(h);
    let h = node(&root, &net);
    assert_eq!(h.shared.lock().unwrap().restored, None);
    assert_eq!(view(&h), expected);
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn ml_dsa_reorg_mempool_restart_and_rule_changes() {
    exercise(false);
}
#[test]
fn snova_reorg_mempool_restart_and_rule_changes() {
    exercise(true);
}
