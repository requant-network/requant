# R3 bounded two-host rehearsal protocol

Frozen before qualification; 2026-12-31. This extends the Dec30 loopback
rehearsal to one existing Mac and one existing VPS under the same operator.
It covers the two-host functional subset of R3. Independent operators,
production load, epoch boundaries, user transfers, public mining and mainnet
activation remain outside this run. Reward balances are not transfer acceptance.
The launch coordinator approved the isolated existing-VPS scope.

## Exact inputs and provenance

- Harness base: node main `f1a3179bc9d30dac177c346e895ece6243046674`.
- Mac node: existing qualified release executable built from
  `a109f694d5acea4fec857c6b4451f805f41f67f2`, SHA256
  `3d0e3477733a17bd6099b141a4f70f629cb4d7aec9964035d7de4a8d67aa1fb6`.
  The coordinator checked that the node/consensus/mining source is unchanged
  at the current base; intervening build-input changes affect the wallet CLI
  dependency/lockfile. This is the existing executable, not a new Mac build.
- Mac CPPminer: existing CPU executable from clean
  `273048fe625ea5b07237d7e31da8a0ad66a13996`, SHA256
  `345de0934980672105b8849ec8c41148965036796395126f2465b01dd2e24283`.
- Linux amd64 node: built from the pinned harness base. Linux CPU miner: built
  from the same CPPminer commit as the Mac, with `CP_PROOF_FFI=OFF`.
  Exact executable hashes and cross-build provenance are in
  `binary-pins.json` and `linux-build/manifest.json`, with reproduction inputs,
  raw compiler/runtime logs and per-file evidence hashes under `linux-build/`.
  Neither executable
  may be substituted after the protocol commit.
- The VPS lacks `libgomp.so.1`. The private fixture carries the already-built
  Debian 12 cross-toolchain runtime (`libgomp1-amd64-cross 12.2.0-14cross1`),
  290264 bytes, SHA256
  `398bac9edf956001e057257aef379800115f7e46cb70953efb675ce0c4d62120`.
  It is pinned in `binary-pins.json`; the remote worker reports its hash and
  the orchestrator verifies it before startup. Only this library is added to
  the private fixture. No binary rebuild or global package installation occurs.
- `r3_two_host.py` reuses the unchanged opaque `CutProxy` and payee/hash helpers
  from `r3_loopback.py`. A narrow worker provides the same real-node RPC checks,
  stopped backup copy and bounded serial CPU mining on each physical host.
  There are no product, signature, consensus, mining algorithm or network
  parameter changes. No GPU is available or claimed.

Record the protocol commit before launching. The harness refuses unfilled Linux
pins, mismatched local/remote binaries, a mismatched deployed worker/helper,
or a remote host that is not Linux x86_64. Its Mac process must report Darwin.
Hostnames and system identities are recorded; both hosts remain one operator.
The required `--protocol-commit` is saved in results. All three Python files,
this protocol and the binary pins must match that committed version byte-for-byte.

## Isolation and transport

One node A runs on the Mac; one node C runs on the VPS. Both use fresh private
regtest directories, `--no-discover --threads 1`, and explicit numeric
`127.0.0.1` RPC/P2P listeners. No wallet keys, spends, production configuration,
public mining, pool, public peer, auto-update or external payment is used.
Synthetic payee hashes `11` repeated 32 times (A) and `22` repeated 32 times (C)
identify coinbase reward balances without actual wallet secrets.

The control connection is one strict-host-key SSH session launching a JSON-lines
worker under a bounded transient systemd service. The worker starts no node
until explicitly requested. It records binary identity and resource limits
before startup. EOF, failed requests, SIGTERM and its deadline run cleanup of
owned children. Standard output carries only JSON responses; logs use files
and standard error.

The P2P path is A -> Mac opaque CutProxy -> numeric-loopback SSH `-L` listener
-> VPS C's numeric-loopback P2P listener. The SSH forward is explicitly
`127.0.0.1:local_port:127.0.0.1:remote_port`, with strict host-key checking,
batch mode, `-F /dev/null` and exit-on-forward-failure. RPC stays on each host's loopback and
the worker invokes it locally. No firewall changes or public listener is needed.
The VPS service has `IPAddressDeny=any` and `IPAddressAllow=localhost`; its
parent SSH transport supplies the external link. It cannot discover public
peers or dial public destinations.

CutProxy closes its live sockets and rejects new connections while cut. Both
real nodes stay running and responsive during the partition. The proxy also
stays cut through each stopped-node restart/restore until the retained tip and
zero-peer startup checks pass, preventing automatic-reconnect races.

## Frozen workload and assertions

All CPU miners are serial, one thread, batch 4, `--blocks 1 --seconds 3`.
The batch size is the minimum accepted by the pinned miner. Actual RPC heights
control progress; the miner's accepted counter can include side branches.

1. A starts at genesis and mines at least 3 blocks. Fresh VPS C starts at genesis,
   joins via the SSH/proxy path and synchronizes the real active chain.
2. Cut the live P2P path and require zero peers on both nodes. A adds at least
   4 blocks while C remains responsive at its old tip. C adds at least 2 blocks
   on its own shorter, lower-chainwork competing branch. Record both branches
   and C's positive immature reward balance.
3. Rejoin. Require matching height, tip, chainwork, complete active-chain hash
   list, supply/UTXO audit and both payee reward balances. Require C to adopt
   A's recorded branch and its orphaned C reward to disappear completely.
4. Isolate C, stop it cleanly and copy its complete stopped directory to a new
   backup directory. Record SHA256 of every backup file. A mines 2 more blocks.
   Restart C from its original directory, require the retained tip before any
   reconnect, then rejoin and require full agreement.
5. Isolate and stop C again. Copy the original backup to a separate new restored
   directory, preserving originals. Require identical file hashes before
   startup. Require the original backup tip at isolated startup, then reconnect
   and require full agreement with the newer chain.
6. On the restored chain, mine at least one new block using the physical VPS
   CPU miner and require full agreement and increased C reward balance on A.
   Then mine at least one new block using the physical Mac CPU miner and require
   full agreement and increased A reward balance on C. Compare confirmed plus
   immature amounts so routine reward maturation does not obscure an increase.
7. Stop both nodes cleanly and shut down the remote worker. Save owned PID/exit
   status, resource samples and final results. The coordinator independently
   verifies service/process cleanup and loopback listener evidence.

## Predeclared resource and time budgets

- Whole orchestration and worker: 600-second signal deadlines, plus bounded
  cleanup. VPS service: `RuntimeMaxSec=600`, `MemoryMax=512M`, `CPUQuota=25%`,
  `TasksMax=64`. These are containment limits, not capacity or SLA claims.
- Mac watchdog: combined orchestrator/descendant RSS at most 768 MiB; VPS worker
  watchdog: worker/descendant RSS at most 512 MiB (in addition to cgroup memory).
  Sampling every 0.25 s; watchdog failure aborts. Each host's entire run output
  directory is capped at 128 MiB; each inherited process has 32 MiB per-file
  limit, nice +10 and 60 seconds of process CPU time.
- Startup, synchronization, partition observation and rejoin: 60 seconds each.
  Each miner subprocess: 20-second deadline; each mining request is bounded
  to requested blocks plus five attempts and a 180-second remote response
  deadline. Other remote responses: 60 seconds. Node stop: 15 seconds.
- Active-chain height never exceeds 32. No transaction or throughput load,
  epoch transition, long soak, independent operator or GPU result is claimed.
- Cleanup targets only owned handles. Closing the control input requests
  remote cleanup; the transient service deadline independently bounds a broken
  control path. An SSH exit code alone is not proof of remote cleanup: saved
  worker results and coordinator service/process evidence are required.

## Invocation and evidence

The coordinator deploys `r3_two_host_worker.py` and unchanged `r3_loopback.py`
beside the Linux binaries, prepares an argv JSON file for the SSH/systemd launch,
and checks hashes, runtime libraries and service containment before qualification.
No node or miner starts during preparation. The worker CLI is:

```sh
/usr/bin/python3 -u r3_two_host_worker.py \
  --node /absolute/path/requantd --miner /absolute/path/cppminer \
  --output /absolute/path/new-attempt-directory \
  --node-sha FROZEN_LINUX_NODE_SHA256 --miner-sha FROZEN_LINUX_MINER_SHA256
```

The systemd worker's environment sets `LD_LIBRARY_PATH` to the fixture's single
absolute `lib/` directory. Preflight `ldd` uses that same command-scoped value.
The worker requires this one directory and verifies its `libgomp.so.1` hash;
system library locations and the user's shell environment remain untouched.

The Mac orchestration CLI is:

```sh
python3 scripts/acceptance/r3_two_host.py \
  --node /private/tmp/requant-acceptance-20261228/node-build/release/requantd \
  --miner /private/tmp/requant-acceptance-20261228/CPPminer/build/c3/cppminer \
  --output /private/tmp/requant-r3-two-host-run-20261231-attempt-N \
  --remote-launch-json /absolute/path/remote-launch-argv.json \
  --ssh-host root@EXISTING_VPS --ssh-key /absolute/path/existing-identity \
  --protocol-commit FULL_FROZEN_COMMIT_SHA
```

Do not overwrite an attempt. Preserve failures, raw results, phase durations,
per-host resource samples, commands, binary/script hashes, full chain/fork
snapshots, backup manifest, process logs and cleanup evidence. Archive evidence
without disposable node state. The coordinator reviews the complete run and
diff before merging any PR. R3 remains open for its wider scope.

## Validation gate

Python syntax validation must pass before the protocol commit. The mandated
offline `scripts/check.py` result is recorded in `precommit-gate.txt`; baseline
toolchain/dependency/formatting failures are not represented as a passing full
regression run. On this host the gate fails because pytest is missing, rustfmt
reports existing differences in untouched Rust files, and locked ICU crates
need Rust 1.88 while the installed toolchain is 1.87. Forge is absent and its
checks are skipped. No crypto analysis or new algorithm work is part of this test.

## Preserved pre-launch attempt and runtime correction

Attempt 1 used frozen commit `3b05fadce9fe5c29a8bfd96091613c5b1ecdf5a0`.
The coordinator's `ldd` preflight found missing `libgomp.so.1` on the existing
VPS and aborted before creating the service or starting any node/miner. Its
deployment and failure diagnostics are retained as setup evidence. The absence
of a remote output directory and service is expected for this pre-launch failure.

The next protocol commit adds the single pinned runtime library above and its
pre-start hash check. Executable pins, workload, limits and recovery assertions
are unchanged. Qualification uses the new commit and a fresh attempt directory.
