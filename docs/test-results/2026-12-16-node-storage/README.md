# N1 block-storage acceptance — 2026-12-16

Source candidate `01d84f99d3ad14af909ab7b5e1bfc561d440c5f7`, base `92fba949`.
No public node binary or consensus rule was changed by these runs.

## Results

- macOS, Rust 1.87.0, `cargo test --locked -p requant-node` — exit 0,
  47 tests passed. This full regression ran before the test-only index comparison
  was expanded. Production `node.rs` and `store.rs` were identical to the final
  candidate. See `macos-node.log`.
- Final candidate, macOS, `cargo test --locked -p requant-node --lib storage_failure_tests -- --nocapture`
  — exit 0, 3 tests passed, including the subprocess helper. Both write and sync
  error recovery scenarios passed with the full index comparison. See
  `macos-storage.log`.
- Final candidate, Linux aarch64, Rust 1.87.0, the same targeted command — exit 0,
  5 tests passed, 1 intentionally ignored requiring a bounded filesystem. These
  cover read-only write failure, failed sync, OS ENOSPC and an incomplete tail
  followed by ENOSPC. See `linux-storage.log`.
- Linux dedicated 2 MiB tmpfs, `REQUANT_STORAGE_TMPFS_ROOT=/failure cargo test --locked -p requant-node --lib node::storage_failure_tests::full_filesystem_stops_and_recovers -- --exact --ignored --nocapture`
  — exit 0, 1 test passed. The filesystem was actually filled to ENOSPC.
  The node exited 1, preserved its previous snapshot and recovered matching
  height, tip, UTXO audit, transaction/output/address index and headers, both
  from the snapshot and full block replay.

Linux ran locally in `rust:1.87.0-bookworm`, manifest
`sha256:251cec8da4689d180f124ef00024c2f83f79d9bf984e43c180a598119e326b84`,
limited to 2 CPUs and 1536 MiB RAM. Source was a read-only archive of the candidate,
copied into the disposable container. Only the dedicated tmpfs was filled; the
host and production filesystems were not. The container was removed after exit 0.

## Independent source review

A separate session reviewed the exact candidate against `92fba949`, including
all acceptance callers and snapshot ordering, and reported no blocking findings.
The shared state mutex excludes a concurrent snapshot of the unsaved chain;
fatal exit occurs before body indexing, header/index changes, relay or success.
Fault handle replacement is compiled only under `cfg(test)`.

The reviewer did not repeat the test suite or deploy the node. Non-blocking
coverage limitation: the sync-error fixture uses `/dev/null`, so it does not
exercise a complete second record surviving a real device sync error. That
uncertain outcome is explicitly documented in the recovery guide. Hardware
power loss, platform-specific disk firmware failures and Windows execution
were not tested. Public deployment/release remains a separate step.
