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

## Results before Linux qualification

- macOS full node suite: 53 tests passed before the final network/signature-validation addition.
- macOS final P1 suite: 8 tests passed (7 scenarios plus the subprocess entry test); the two witness/network corruption cases are included in the existing corruption test.
- `git diff --check`: passed.

The final source SHA and Linux results will be added after running the clean committed source. This document does not claim Linux, Windows, physical power-loss, deep reorganization or mainnet acceptance in advance. No live node binary was replaced.

See [recovery and limitations](../../POOL_ACCOUNTING_RECOVERY.md).
