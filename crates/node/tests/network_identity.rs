//! Public startup stays closed; local storage and wire identities are isolated.
use requant_consensus::{
    block::genesis,
    params::{Network, MAINNET_PENDING},
};
use requant_node::{
    msg::{read_msg, write_msg, Msg},
    node::{start, Config},
    rpc::{hex, request},
};
use serde_json::json;
use std::{path::Path, process::Command, time::Duration};

fn config(path: &Path) -> Config {
    Config {
        net: Network::regtest(),
        datadir: path.into(),
        listen: "127.0.0.1:0".parse().unwrap(),
        rpc: Some("127.0.0.1:0".parse().unwrap()),
        rpc_token: None,
        rpc_cookie: false,
        reject_dust_outputs: false,
        connect: vec![],
        mine_to: None,
        mine_interval: Duration::from_secs(1),
        threads: 1,
        max_reorg: 100,
        peer_interval: Duration::from_secs(1),
        discover: false,
        explorer: None,
        pool: None,
        auto_update: false,
        release_key: requant_node::release::RELEASE_KEY,
        faucet: None,
        notify: Default::default(),
        max_upload: None,
    }
}

#[test]
fn main_cli_and_library_fail_before_creating_data() {
    let path = std::env::temp_dir().join(format!("requant-main-closed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    let result = Command::new(env!("CARGO_BIN_EXE_requantd"))
        .args(["--network", "main", "--datadir"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains(MAINNET_PENDING));
    assert!(!path.exists());
    let mut cfg = config(&path);
    cfg.net.name = "main";
    assert_eq!(start(cfg).err().unwrap().to_string(), MAINNET_PENDING);
    assert!(!path.exists());
}

#[test]
fn rpc_identity_and_genesis_guard_survive_a_real_restart() {
    let path = std::env::temp_dir().join(format!("requant-network-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    let cfg = config(&path);
    let node = start(cfg.clone()).unwrap();
    let info = request(node.rpc.unwrap(), "getinfo", json!([])).unwrap();
    assert_eq!(info["chain_id"], hex(&cfg.net.chain_id));
    assert_eq!(info["genesis"], hex(&genesis(&cfg.net).id(&cfg.net)));
    node.shutdown();
    drop(node);
    std::thread::sleep(Duration::from_millis(600));
    let marker = path.join("regtest/network.identity");
    let old_marker = std::fs::read(&marker).unwrap();
    let block_path = path.join("regtest/blocks.dat");
    let old_blocks = std::fs::read(&block_path).unwrap();
    let mut foreign = cfg.clone();
    foreign.net.genesis_time += 1;
    assert!(start(foreign).err().unwrap().to_string().contains("another network/genesis"));
    assert_eq!(std::fs::read(&marker).unwrap(), old_marker);
    assert_eq!(std::fs::read(&block_path).unwrap(), old_blocks);
    let restarted = start(cfg).unwrap();
    assert_eq!(request(restarted.rpc.unwrap(), "getinfo", json!([])).unwrap()["genesis"], info["genesis"]);
    restarted.shutdown();
    drop(restarted);
    std::thread::sleep(Duration::from_millis(600));
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn p2p_frame_from_another_network_is_rejected() {
    let a: [u8; 4] = Network::test().chain_id[..4].try_into().unwrap();
    let b: [u8; 4] = Network::regtest().chain_id[..4].try_into().unwrap();
    let mut wire = vec![];
    write_msg(&mut wire, &a, &Msg::Ping(7)).unwrap();
    assert!(matches!(read_msg(&mut &wire[..], &a).unwrap(), Msg::Ping(7)));
    assert_eq!(read_msg(&mut &wire[..], &b).unwrap_err().to_string(), "wrong network magic");
}
