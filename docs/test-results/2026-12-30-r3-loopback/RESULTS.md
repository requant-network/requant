# R3 local multi-node rehearsal results

**Passed: 31 recorded assertions** across sync, live partition/rejoin, a competing
fork, restart and stopped-backup restoration. Startup/stop assertions repeat;
this is not 31 distinct scenarios. R3 remains open for its wider release scope.

Run: **2026-12-30 local (Asia/Yekaterinburg)**, started
`2026-12-29T19:24:49Z`. Hardware: Apple M1 Pro, MacBookPro18,3, 10 CPU cores,
16 GiB RAM; macOS 26.6.2. All three nodes and both sequential CPU miner identities
ran on this single Mac.

## Frozen inputs and scope

The [protocol](PROTOCOL.md) was committed at `ebdba2f`; setup corrections were
committed before measurement at `484177d` and `9891af5`. The successful run used
**`9891af52e83a49e181a0ae282b70ecfbc9e02b6f`**, with the exact script SHA recorded
in [source identity](evidence/source-identity.json).

The existing node binary, version 0.18.4, was built at `a109f694`. Its complete
source tree `833f8e7c1e91a88bfdf3c4e69a5fa7bca032cd11` equals clean main
`08b42ab1079d8350adb532f91c1e3588b0350f66`. Node and CPPminer hashes match the
Dec28 C3 manifest and are enforced by the harness. CPPminer is the existing
CPU-only `273048fe` / v0.5-fork.13 build, one thread and batch 4. No binary was
rebuilt, and no product or consensus code was changed.

Fresh regtest directories, numeric loopback endpoints, discovery disabled,
no pool, keys, transactions or public endpoints. Two synthetic payee hashes
identify mining rewards. Existing Dec28 C3 payout/confirmation evidence and
existing Rust sync tests were inspected and not presented as new coverage.

## Observed behavior

| Scenario | Recorded result |
|---|---|
| Fresh startup and late join | A starts at genesis; B then C synchronize the same active chain at height 3. |
| Live network cut | The TCP proxy closes C's P2P link while C stays alive with zero peers; A/B advance to 7, C remains at 3. |
| Competing branch | C mines to 5 while isolated; A/B remain at 7. Both branches and distinct tips are preserved in raw evidence. |
| Rejoin/reorganization | C adopts A's height-7 branch. Its old reward changes from 375,999,731 confirmed + 375,999,641 immature atoms to zero. |
| Restart | B is stopped at 7; A advances to 9. B restarts with its retained tip before peers are added, then catches up to 9. |
| Backup restoration | A complete stopped-B backup is copied to a fresh directory, every file's SHA256 matches, and the restored node reports the old height-7 tip before reconnecting and catching up to 9. |
| Continued relay | C mines a new block at 10 and all three nodes agree again, including its new 399,999,141-atom immature reward. |
| Cleanup | All 17 child invocations exited 0; a separate post-run PID check found none remaining. |

At every agreement point, the harness compares height, tip and chainwork, the
**entire active-chain hash list**, `auditsupply` including the UTXO commitment,
and both test-payee balances. The supply audit reports `ok=true` throughout.
The final common tip is
`121ca29324f11d0de9d28fde9ad58abf21503fd9131d47601f927edc7923373e`.
Final UTXO hash:
`64996ef70423f6991e2b868eabe6637f9574734f9efa63505321076df05489c8`;
18 UTXOs, issued and held supply both 3,999,995,704 atoms.

## Bounds and measurements

The run finished in **12.5011 seconds** against a 240-second deadline. Peak
sampled combined RSS was **54,820,864 bytes (52.3 MiB)**, and peak sampled run size
was **5,613,079 bytes (5.35 MiB)**, below the 768 MiB / 128 MiB abort thresholds.
No resource violation was recorded. Final active height was 10, below the cap 32.

All recorded startup/agreement polling waits were below 0.07 seconds, against
the declared 30-second polling deadline. Rejoin measured 0.0523 s, restart
catch-up 0.0699 s and backup catch-up 0.0603 s. These polling durations start
**after** the `addpeer` RPC returns; they are observations from a tiny local
functional smoke, not end-to-end production recovery latency or a load SLA.

## Preserved attempts and validation limits

| Attempt | Frozen code | Outcome |
|---|---|---|
| 0 | `ebdba2f` | Sandbox refused `os.nice(10)` before any child started. [Setup record](attempt-0-setup.json). Limits retained; setup moved into failure recording. |
| 1 | `484177d` | Node reached genesis; miner rejected unsupported batch 1 before mining. Both children exited. [Raw result](attempt-1/results.json). Corrected to its minimum supported batch 4. |
| 2 | `9891af5` | Full scoped rehearsal passed; no assertion or node failure. [Raw result](evidence/results.json). |

Python syntax validation passed. The repository-wide precommit gate was invoked
but was **not green**: system Python lacks pytest, system Rust 1.87 is too old for
locked ICU dependencies (require 1.88), and rustfmt reports untouched baseline
formatting; Forge is absent. [Full baseline gate output](precommit-gate.txt).
The launch coordinator requested no repeated full suite or system tool changes
for this existing-binary smoke. This report does not claim a fresh full Rust
suite, CI acceptance, or resolution of those baseline gate limitations.

The parent coordinator reviewed the protocol before execution and independently
inspected the raw fork, rejoin, restart, backup and resource evidence afterward.
That is evidence review, not another operator's independent execution or a
GitHub approval.

## Remaining R3 work

Independent physical hosts and independent sustained hash-power sources, epoch
boundary, agreed production workload and latency/recovery targets, broader
faults including unclean failure, and transaction/pool payout reconciliation
remain open. The backup here is a local copy taken after graceful stop, not a
remote backup service or power-loss test. Regtest's small work parameters and
short chain do not qualify production capacity. No mainnet/public deployment,
real payment, release publication, SSH audit or RTX 5070 work occurred.

Evidence JSON is under [evidence/](evidence/); complete process logs are in
[process-logs.tar.gz](evidence/process-logs.tar.gz). Disposable node state is
excluded. [Evidence SHA256 manifest](evidence-sha256.json) covers the report,
protocol, attempts and retained evidence files (excluding the manifest itself).
