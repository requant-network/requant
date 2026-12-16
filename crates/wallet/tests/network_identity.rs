use requant_consensus::{
    block::genesis,
    params::{MainnetLaunch, Network},
    tx::{pkh, Input, OutPoint, Output, Tx},
    u256::U256,
};
use requant_wallet::{
    backend::check_network_info,
    hd,
    wallet::{Unsigned, WalletFile},
};
use serde_json::json;

fn main_candidate() -> Network {
    MainnetLaunch {
        genesis_time: 1_800_000_000,
        genesis_target: U256::low_mask(229),
        dev_fund: [42; 32],
        wallet_coin_type: 777_777,
        seeds: &["a.example:9333", "b.example:9333"],
    }
    .network()
    .unwrap()
}

#[test]
fn same_phrase_separates_main_keys_and_preserves_legacy_recovery() {
    let entropy = [7; 32];
    let seed = hd::seed_of(&entropy, "");
    let test = Network::test();
    let main = main_candidate();
    let old = WalletFile::new(&test, &entropy, None, &[0; 16], &[0; 24]).unwrap();
    let new = WalletFile::new(&main, &entropy, None, &[0; 16], &[0; 24]).unwrap();
    let legacy_key = hd::Node::derive(&seed[..], &[44, 1, 0, 0, 0]);
    let legacy_key = ed25519_dalek::SigningKey::from_bytes(&legacy_key.key);
    assert_eq!(old.receive[0], pkh(&legacy_key.verifying_key().to_bytes()));
    assert_ne!(old.receive[0], new.receive[0]);
    let mut text: serde_json::Value = serde_json::from_str(&old.to_text()).unwrap();
    text.as_object_mut().unwrap().remove("coin_type");
    assert_eq!(WalletFile::parse(&text.to_string()).unwrap().receive, old.receive);
    let restored = WalletFile::parse_for_network(&main, &new.to_text()).unwrap();
    assert_eq!(restored.receive, new.receive);
    assert!(restored.keyring(&seed).contains_key(&new.receive[0]));
    assert!(WalletFile::parse_for_network(&main, &old.to_text()).is_err());
    let mut wrong: serde_json::Value = serde_json::from_str(&new.to_text()).unwrap();
    wrong["coin_type"] = json!(1);
    assert!(WalletFile::parse_for_network(&main, &wrong.to_string()).is_err());
    wrong.as_object_mut().unwrap().remove("coin_type");
    assert!(WalletFile::parse_for_network(&main, &wrong.to_string()).is_err());
}

#[test]
fn offline_candidate_payment_uses_the_main_path_and_signing_domain() {
    let net = main_candidate();
    let seed = hd::seed_of(&[7; 32], "");
    let w = WalletFile::new(&net, &[7; 32], None, &[0; 16], &[0; 24]).unwrap();
    let prev = Tx::Coinbase { height: 1, extra: vec![], outputs: vec![Output { value: 10000, pkh: w.receive[0] }] };
    let payment = Unsigned {
        network: "main".into(),
        paths: vec![(0, 0)],
        change: vec![(1, 1, 0)],
        tx: Tx::Transfer {
            inputs: vec![Input::new(OutPoint { txid: prev.txid(), vout: 0 })],
            outputs: vec![Output { value: 5000, pkh: [9; 32] }, Output { value: 4000, pkh: w.change[0] }],
        },
        prev: vec![prev],
    };
    assert_eq!(payment.review_for_network(&net, &seed).unwrap().fee, 1000);
    assert!(payment.review_for_network(&Network::test(), &seed).is_err());
    let tx = payment.sign(&net, &seed);
    tx.check_standalone(&net.chain_id).unwrap();
    assert!(tx.check_standalone(&Network::test().chain_id).is_err());
}

#[test]
fn endpoint_identity_requires_main_genesis_and_rejects_conflicting_test_identity() {
    let main = main_candidate();
    let good = json!({"network": "main", "chain_id": requant_node::rpc::hex(&main.chain_id),
        "genesis": requant_node::rpc::hex(&genesis(&main).id(&main))});
    check_network_info(&main, &good).unwrap();
    for field in ["chain_id", "genesis", "network"] {
        let mut bad = good.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(check_network_info(&main, &bad).is_err());
    }
    let test = Network::test();
    assert!(check_network_info(&test, &good).is_err());
    check_network_info(&test, &json!({"network": "test"})).unwrap();
    assert!(check_network_info(&test, &json!({"network": "test", "genesis": "wrong"})).is_err());
}

#[test]
fn main_wallet_cli_cannot_create_keys_before_launch_parameters_exist() {
    let path = std::env::temp_dir().join(format!("requant-main-wallet-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_requant-wallet"))
        .args(["create"])
        .arg(&path)
        .args(["--network", "main", "--no-passphrase"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains(requant_consensus::params::MAINNET_PENDING));
    assert!(!path.exists());
}
