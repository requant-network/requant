# R3 bounded loopback rehearsal protocol

Frozen before measurement; 2026-12-30. This is a functional local subset of R3,
not independent-host, production load, epoch-boundary or payment acceptance.
The launch coordinator approved this scope before execution.

## Exact inputs and previous coverage

- Node source: main `08b42ab1079d8350adb532f91c1e3588b0350f66`, tree
  `833f8e7c1e91a88bfdf3c4e69a5fa7bca032cd11`.
- Existing release binary was built at clean `a109f694d5acea4fec857c6b4451f805f41f67f2`,
  whose complete source tree is identical. Node SHA256:
  `3d0e3477733a17bd6099b141a4f70f629cb4d7aec9964035d7de4a8d67aa1fb6`.
- Existing real CPPminer CPU binary: clean `273048fe625ea5b07237d7e31da8a0ad66a13996`,
  SHA256 `345de0934980672105b8849ec8c41148965036796395126f2465b01dd2e24283`.
  The harness refuses different binaries. Source/build provenance and hashes
  were checked against the Dec28 C3 report before this protocol was written.
- Dec28 C3 already covered real CPU mining, reward maturity/spending, pool payment
  amounts, 9/10 confirmations and one-node restart. Do not repeat those claims.
- Existing `crates/node/tests/two_nodes.rs` covers sync, transaction relay,
  restart, discovery, headers-first sync from two peers and package recovery.
  This rehearsal adds process-level, live TCP partition with competing branches,
  rejoin, a stopped node's backup copy restoration and end-to-end state evidence.

## Workload, recovery criteria and isolation

Three `requantd` processes on one Mac, with fresh regtest directories and explicit
numeric loopback listeners. Discovery is off; no configured public peers,
auto-update, wallet keys, pool, public mining or external payment. No product,
consensus, signature, mining algorithm or network parameter changes.

A and B connect directly; C initially reaches B through an opaque TCP proxy. The
proxy drops live sockets and refuses new ones while partitioned. C remains alive
and responsive to RPC. Real CPPminer subprocesses mine sequentially with one CPU
thread and batch 4 (the minimum accepted by this miner). Two synthetic payee hashes identify A/C rewards, without any
private keys or spends. These are two local miner identities, not independent
physical sources of hash power. Actual RPC heights determine progress; the miner's
accepted counter can include side branches and is not a height increment.

1. A starts at genesis and mines at least 3 blocks; fresh B and C join and sync.
2. Cut C's P2P link, assert zero peers and unchanged C tip while A adds 4 blocks.
   C adds 2 blocks on its isolated shorter branch. Verify the branches differ.
3. Rejoin C. Require identical height, tip, chainwork, full active-chain hash list,
   supply audit/UTXO commitment and both payee balances across all nodes. Require
   C's orphaned coinbase credit to disappear from the active state.
4. Stop B cleanly and copy its complete stopped data directory. Mine 2 blocks on A.
   Restart B from the original directory, first check its retained tip without
   peers, then reconnect and require full agreement.
5. Stop B, restore the original backup into a new directory and compare every
   file's SHA256 before startup. Check the original backup tip before connecting,
   then catch up. Mine one new C block and require all three nodes to agree again.
6. Stop every owned process and save PID/exit evidence. Preserve failed attempts.

## Predeclared budgets

- Whole harness: 240-second signal deadline; each startup/sync/rejoin: 30 seconds;
  each miner: 10 seconds (miner also has a 3-second argument); node stop: 15 seconds.
- Active-chain height must stay at or below 32; no target throughput or transaction
  load. CPU mining is serial and one thread per process; all child processes use
  nice +10 and OS CPU-time limit 60 seconds each.
- Watchdog samples combined owned-process RSS and run-directory size every 0.25 s,
  aborting above 768 MiB RSS or 128 MiB disk. Per-file OS limit: 32 MiB.
  These are resource abort thresholds, not a measured capacity/SLA claim.
- Process cleanup targets only handles created by this harness. Existing data,
  owner wallets, services and public configuration are untouched.

## Invocation

```sh
python3 scripts/acceptance/r3_loopback.py \
  --node /private/tmp/requant-acceptance-20261228/node-build/release/requantd \
  --miner /private/tmp/requant-acceptance-20261228/CPPminer/build/c3/cppminer \
  --output /private/tmp/requant-r3-run-20261230
```

Record the protocol commit before launching. Save raw results, phase durations,
resource samples, fork/chain snapshots, backup manifest, commands, executable
hashes and cleanup status. Copy evidence without disposable node state; retain
logs in a compressed archive if useful. R3 remains open for its wider scope.

## Precommit repository gate limitation

The repository-mandated `scripts/check.py` was invoked offline before the protocol
commit. It is not green in this environment: the system Python lacks pytest,
rustfmt reports formatting differences in untouched baseline Rust files, and
locked ICU dependencies reject system Rust 1.87 (require 1.88). Forge is absent.
See `precommit-gate.txt`. No product source was changed or rebuilt for this
rehearsal; Python syntax validation passed. This does not claim a new full Rust
regression run or clear those existing gate limitations.

## Setup correction before the first node measurement

The first launch at protocol commit `ebdba2f` was refused by the sandbox at
`os.nice(10)`, before any child started. `attempt-0-setup.json` preserves that
observation. Limit setup is now inside the result-recording try/finally. Retry
requires tool-level permission for the same bounded local process; no limit,
endpoint or acceptance criterion is weakened. The full baseline gate was not
repeated, following the launch coordinator's instruction to reuse its failure.

The next attempt (`484177d`) started one node at genesis but CPPminer rejected
`--batch 1` before mining: its minimum accepted positive multiple is 4. Both
owned children exited; no node fault or chain divergence occurred. The harness
and workload now use batch 4, with one thread and unchanged budgets/assertions.
Raw attempt evidence is retained in `attempt-1/`; the corrected harness is
committed before retry.
