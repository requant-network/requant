# P1 pool payout qualification — 2026-12-16

## Test contract

The fixture gives two miners 10,000 and 20,000 atoms and exactly one mature pool input on a private regtest chain. A subprocess exits at each listed boundary. The parent reloads the durable ledger, reconciles/retries, mines a payment, verifies both recipients' UTXOs and restarts again. Owed plus paid stays 30,000 atoms; a relayed payout must already have a durable debit and its exact signed bytes; no second payment/debit is allowed.

| Scenario | Coverage |
|---|---|
| Process exit | Prepared, before write, after write, file flush, rename, directory flush, durable commit, after broadcast |
| Injected I/O failure | Before write, after write, file flush, rename, directory flush; pool stays paused and never relays the uncommitted payout |
| Reconciliation exit | After confirmation/refund transition in memory, before saving; two reloads do not repeat the debit/refund |
| Mempool loss | Retry same txid; pending inputs cannot fund another payout |
| Corrupt ledger | Truncated/missing fields, duplicate keys, checksum mismatch, inconsistent counters, wallet mismatch, missing initialized ledger |
| Corrupt payout | Missing/invalid raw bytes, wrong txid/status/total, duplicate transaction, damaged signature and wrong signing network despite unchanged txid |
| Migration and ownership | Valid legacy ledger upgrade, wrong network rejection, exclusive writer lock and lock release |

## Results

- macOS full node suite: 53 tests passed before the final network/signature-validation addition.
- macOS final P1 suite: 8 tests passed (7 scenarios plus the subprocess entry test); the two witness/network corruption cases are included in the existing corruption test.
- `git diff --check`: passed.

- Linux aarch64, Rust 1.87.0: final P1 suite **8 passed**, existing pool shares/blocks/payouts integration **1 passed**. Exit 0.
- Clean source: `34087cd98062f2c2a46e367068321a8eaad8a1bc`. Read-only archive copied into a temporary container; 2 CPUs, 1,536 MiB RAM. Image digest and log checksums: [manifest.json](manifest.json).
- Logs: [macOS full suite before final signature checks](macos-full-before-signature-check.log), [macOS final P1](macos-final-p1.log), [Linux final P1 and pool integration](linux-final-p1.log). Local checkout paths are replaced with `<checkout>`.

Windows execution, physical power-loss, deep reorganization and mainnet acceptance remain open. No live node binary was replaced. This is self-review plus automated qualification, not an independent financial audit. The temporary Linux container was removed on completion.

See [recovery and limitations](../../POOL_ACCOUNTING_RECOVERY.md).
