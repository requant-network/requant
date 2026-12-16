//! Storage failures terminate a child node, leaving the last durable state recoverable.
use super::*;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::Command;

fn test_node(dir: &Path) -> Handle {
    start(Config {
        net: Network::regtest(),
        datadir: dir.to_path_buf(),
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

fn next_block(h: &Handle) -> Block {
    let mut st = h.shared.lock().unwrap();
    let (mut b, seed) = st.new_work(&[7; 32]);
    let epoch = st.chain.epoch(&seed);
    b.claim = mine(&st.chain.net, &epoch, &b.header, 0, 100_000).expect("regtest proof");
    b
}

fn state(h: &Handle) -> serde_json::Value {
    let st = h.shared.lock().unwrap();
    let mut indexed = Vec::new();
    let mut owners = std::collections::BTreeSet::new();
    for height in 0..=st.chain.height() {
        let block = st.chain.block(&st.chain.active_id(height).unwrap()).unwrap();
        for tx in &block.txs {
            let id = tx.txid();
            let location = st.index.locate(&id).map(|p| (p.height, p.block, p.pos));
            let outputs: Vec<_> = tx
                .outputs()
                .iter()
                .enumerate()
                .map(|(vout, output)| {
                    owners.insert(output.pkh);
                    st.index
                        .output(&requant_consensus::tx::OutPoint { txid: id, vout: vout as u32 })
                        .map(|o| (o.value, o.pkh))
                })
                .collect();
            indexed.push(serde_json::json!([id, location, outputs]));
        }
    }
    let histories: Vec<_> = owners
        .into_iter()
        .map(|owner| {
            let events: Vec<_> =
                st.index.history(&owner, usize::MAX).iter().map(|e| (e.height, e.txid, e.received, e.sent)).collect();
            (owner, events)
        })
        .collect();
    serde_json::json!({
        "index_tip": st.index.tip(), "index_height": st.index.height(),
        "indexed": indexed, "histories": histories,
        "height": st.chain.height(), "tip": st.chain.tip(), "utxo": st.chain.utxo_audit(),
        "transactions": st.index.tx_count(), "addresses": st.index.address_count(),
        "headers": st.headers.height(),
    })
}

fn stop(h: Handle) {
    h.shutdown();
    std::thread::sleep(Duration::from_millis(600));
}

#[test]
fn storage_failure_child() {
    let Some(root) = std::env::var_os("REQUANT_STORAGE_FAILURE_DIR") else { return };
    let root = PathBuf::from(root);
    let dir = failure_dir(&root);
    let h = test_node(&dir);
    let decode = |name| Block::decode(&std::fs::read(root.join(name)).unwrap(), &Network::regtest()).unwrap();
    h.shared.lock().unwrap().process_block(decode("first.block"), None).unwrap();
    persist(&h.shared);
    let disk = dir.join("regtest");
    std::fs::copy(disk.join("chainstate.bin"), root.join("snapshot-before.bin")).unwrap();
    let fault = std::env::var("REQUANT_STORAGE_FAILURE_KIND").unwrap();
    let file = match fault.as_str() {
        "disk-full" => {
            // Exhaust the current record's page too, so the next append must allocate a page.
            // Zero padding is an incomplete tail and must be discarded during recovery.
            let blocks = OpenOptions::new().write(true).open(disk.join("blocks.dat")).unwrap();
            let size = blocks.metadata().unwrap().len();
            blocks.set_len(size.div_ceil(4096) * 4096).unwrap();
            let mut fill = File::create(disk.join("filler")).unwrap();
            // The Linux acceptance container supplies a dedicated, bounded tmpfs for this path.
            loop {
                if let Err(e) = fill.write_all(&[0; 4096]) {
                    assert_eq!(e.raw_os_error(), Some(28), "expected ENOSPC filling disposable tmpfs");
                    break;
                }
            }
            OpenOptions::new().append(true).open(disk.join("blocks.dat")).unwrap()
        }
        "readonly" => File::open(disk.join("blocks.dat")).unwrap(),
        "sync" => OpenOptions::new().write(true).open("/dev/null").unwrap(),
        "full" | "torn" => {
            if fault == "torn" {
                // A failed write may leave the prefix of a record. Retain one on the real file
                // before making the next write return the OS's ENOSPC error.
                OpenOptions::new()
                    .append(true)
                    .open(disk.join("blocks.dat"))
                    .unwrap()
                    .write_all(&[9, 0, 0, 0, 1])
                    .unwrap();
            }
            OpenOptions::new().write(true).open("/dev/full").unwrap()
        }
        _ => panic!("unknown fault"),
    };
    let mut st = h.shared.lock().unwrap();
    st.store.replace_writer_for_test(file);
    st.process_block(decode("second.block"), None).unwrap();
    panic!("node survived a block storage failure");
}

fn failure_dir(root: &Path) -> PathBuf {
    match std::env::var_os("REQUANT_STORAGE_TMPFS_ROOT") {
        Some(base) => PathBuf::from(base).join(root.file_name().unwrap()),
        None => root.join("failed"),
    }
}

fn recover_after_fault(fault: &str) {
    let root = std::env::temp_dir().join(format!("requant-storage-failure-{}-{fault}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let healthy = test_node(&root.join("healthy"));
    let first = next_block(&healthy);
    std::fs::write(root.join("first.block"), first.encode()).unwrap();
    healthy.shared.lock().unwrap().process_block(first, None).unwrap();
    let expected = state(&healthy);
    let second = next_block(&healthy);
    std::fs::write(root.join("second.block"), second.encode()).unwrap();
    stop(healthy);

    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "node::storage_failure_tests::storage_failure_child", "--nocapture"])
        .env("REQUANT_STORAGE_FAILURE_DIR", &root)
        .env("REQUANT_STORAGE_FAILURE_KIND", fault)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&child.stderr);
    assert_eq!(child.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("fatal: cannot persist block at height 2"), "{stderr}");
    let failed = failure_dir(&root);
    let disk = failed.join("regtest");
    if fault == "disk-full" {
        assert!(stderr.contains("No space left on device"), "{stderr}");
        std::fs::remove_file(disk.join("filler")).unwrap();
    }
    assert_eq!(
        std::fs::read(disk.join("chainstate.bin")).unwrap(),
        std::fs::read(root.join("snapshot-before.bin")).unwrap(),
        "no unsafe snapshot after failure"
    );

    let restored = test_node(&failed);
    assert_eq!(state(&restored), expected, "snapshot recovery matches healthy node");
    stop(restored);
    std::fs::remove_file(disk.join("chainstate.bin")).unwrap();
    let replayed = test_node(&failed);
    assert_eq!(state(&replayed), expected, "full replay matches healthy node");
    assert_eq!(Store::open(&disk).unwrap().1.len(), 1, "only the durable record remains");
    stop(replayed);
    if !failed.starts_with(&root) {
        std::fs::remove_dir_all(failed).unwrap();
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn write_failure_stops_and_recovers() {
    recover_after_fault("readonly");
}

#[test]
#[cfg(unix)]
fn sync_failure_stops_and_recovers() {
    recover_after_fault("sync");
}

#[test]
#[cfg(target_os = "linux")]
fn enospc_stops_and_recovers() {
    recover_after_fault("full");
}

#[test]
#[cfg(target_os = "linux")]
fn enospc_with_torn_tail_stops_and_recovers() {
    recover_after_fault("torn");
}

#[test]
#[cfg(target_os = "linux")]
#[ignore = "requires REQUANT_STORAGE_TMPFS_ROOT on an isolated bounded tmpfs"]
fn full_filesystem_stops_and_recovers() {
    assert!(std::env::var_os("REQUANT_STORAGE_TMPFS_ROOT").is_some());
    recover_after_fault("disk-full");
}
