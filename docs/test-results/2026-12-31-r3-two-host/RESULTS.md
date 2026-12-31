# R3 bounded two-host rehearsal results

**PASS for the two-host functional subset of R3.** One measured run on a Mac
ARM64 host and an existing Linux x86_64 VPS passed all 29 assertions in 36.2612
seconds on 2026-12-31. Both hosts were controlled by the same operator.
The frozen qualification commit was
`bcfcb14a0ff0cfea18159b5f156200d9624999dc`; the harness checked its own files,
the protocol, binary pins, deployed helper and scoped runtime hash before
starting either node. No product source changed.

## Observed recovery

| Stage | Mac A height | VPS C height | Result |
|---|---:|---:|---|
| Fresh VPS joins the existing Mac chain | 3 | 3 | Full state agreement |
| Live TCP partition and competing mining | 7 | 5 | Distinct tips; both nodes live with zero peers |
| Rejoin | 7 | 7 | VPS adopts higher-chainwork Mac branch; orphan reward removed |
| Original VPS directory restart | 9 | 9 | Retained height-7 tip checked before reconnect |
| Stopped backup restored into a new directory | 9 | 9 | All backup hashes match; height-7 tip checked before reconnect |
| New block mined on the physical VPS | 10 | 10 | New VPS reward relayed to Mac |
| New block mined on the physical Mac | 11 | 11 | New Mac reward relayed to VPS |

Every agreement compared height, tip, chainwork, the full active-chain hash
list, supply/UTXO audit and both reward balances. The isolated VPS reward was
751,999,372 atoms in total; rejoin removed it completely. After restoration,
the VPS contributed a new 399,999,141-atom reward and the Mac a new
399,999,046-atom reward. These are coinbase reward-balance observations, not
user transfers or payment acceptance. Mining used one CPU thread per serial
miner process; no GPU or wallet secrets were used.

The final shared tip at height 11 was
`c14d311a7ac292c9586a1c64e95e73cb7cf6d7a6db07f50a4ca92a639f8bbdc1`.
The live partition rejoin took 1.4306 seconds, original-directory restart
rejoin 1.6381 seconds, and backup rejoin 1.5399 seconds in this single bounded
run. These observations are not recovery-time guarantees or load benchmarks.

## Containment and cleanup

| Sampled resource | Mac | VPS |
|---|---:|---:|
| Peak owned-process RSS | 57,802,752 bytes | 41,119,744 bytes |
| Peak run-directory size | 4,988,768 bytes | 155,798 bytes |
| RSS abort threshold | 768 MiB | 512 MiB |
| Disk abort threshold | 128 MiB | 128 MiB |

No watchdog violation occurred. Effective VPS service properties confirmed
512 MiB memory, 25% CPU quota, 64 tasks and a ten-minute deadline, with network
access limited to loopback. Live `ss` and `lsof` observations confirmed both
nodes' RPC/P2P listeners bound only to `127.0.0.1`. The P2P link used strict
host-key SSH forwarding and the opaque cuttable loopback proxy.

All 11 Mac-owned node/miner children and all 6 VPS-owned node/miner children
exited with code 0; remote control also exited 0. The transient service was
gone and both attempts' private VPS directories were removed. The coordinator's
before/after preservation check passed: five existing services, 22 container
identities and the production node's identity were unchanged; the existing
coordinator API returned HTTP 200 before and after the rehearsal.

## Preserved preparation failure and validation limits

Attempt 1 at `3b05fadce9fe5c29a8bfd96091613c5b1ecdf5a0` stopped at `ldd`
preflight because the VPS lacked `libgomp.so.1`. No service, node or miner
started. Its failure, dependency output and cleanup evidence remain in
`evidence/attempt-1/`. The corrected protocol pinned the trusted cross-build
runtime and loaded it only through the temporary service's `LD_LIBRARY_PATH`;
the node/miner executable hashes stayed unchanged. Attempt 2 is the only
measured qualification run.

Python syntax, CLI entrypoints, committed-file identities and evidence hashes
were checked. The mandated offline repository gate was invoked before both
implementation commits and produced the same recorded baseline failures:
pytest missing, existing rustfmt differences, Rust 1.87 versus locked crates
requiring 1.88; Forge was absent. This report does not claim a new full Rust
regression run. The coordinator reviewed the harness, live results, containment
and preservation evidence before this report was prepared.

See [PROTOCOL.md](PROTOCOL.md), [EVIDENCE.md](EVIDENCE.md),
[binary-pins.json](binary-pins.json) and
[evidence-sha256.json](evidence-sha256.json). R3 remains open for independent
operators, production load, epoch transitions and user transfers. This run
does not authorize public mining or mainnet activation.
