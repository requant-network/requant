# Block storage failure recovery

The node must not advertise or acknowledge a block that its block store failed to
write and synchronize. Consensus acceptance currently mutates the in-memory
chain before storage. On an append or `sync_data` error, the process therefore
logs a fatal storage error and exits with status 1 before updating the index,
relaying the block or returning success. It deliberately skips graceful shutdown
and snapshot persistence. The previously saved snapshot remains usable.

This applies to blocks received from peers, submitted through RPC and mined
locally, all of which use the same acceptance path. It does not change consensus,
block formats, network parameters or activation rules.

## Operator recovery

1. Stop repeated service restarts and inspect the fatal error in the service log.
2. Restore sufficient free disk space or correct the underlying storage failure.
   Preserve `blocks.dat`, `chainstate.bin` and the service log. Do not remove
   blocks to make room.
3. Restart the node. It loads a matching snapshot and replays its durable tail,
   or rebuilds state from the block file. An incomplete final record is discarded.
4. Check height, tip hash and synchronization against an independent healthy
   node. A complete record surviving a failed sync may be replayed after restart;
   a sync error cannot establish whether those bytes reached durable storage.

Fatal errors appear in stderr/systemd logs. Existing stand monitoring reports
node/API unavailability and stale chain height. External notification delivery
remains deferred by the owner. Continuous service restart on a persistent I/O
fault is not a successful recovery.

## Isolated acceptance

`cargo test --locked -p requant-node` includes subprocess regressions for write
and sync failures, plus Linux ENOSPC and torn-tail cases. The fault handles exist
only in test builds. Tests compare restored height, tip, the UTXO audit, indexed
transaction locations and outputs, address histories and header height with a
healthy reference, both with a snapshot and after full replay.

A separate Linux-only test fills a bounded disposable filesystem. Run the node
unit-test executable inside a container with `--tmpfs /failure:rw,size=2m` and
`REQUANT_STORAGE_TMPFS_ROOT=/failure`, passing
`--exact node::storage_failure_tests::full_filesystem_stops_and_recovers --ignored --nocapture`.
Never point that variable at a production filesystem. It must be an isolated
bounded tmpfs, empty before the test. The regression fills it to ENOSPC, submits
a valid block, requires fatal exit 1, frees its filler and verifies recovery.
This is not a claim of hardware power-loss testing.
