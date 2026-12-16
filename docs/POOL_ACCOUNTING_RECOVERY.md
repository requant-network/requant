# Pool payout durability and recovery

## Scope

P1 makes the outgoing payout and miner debit one durable state transition before transaction submission. P2 retains and reconciles every signed payout across changes of the active chain. Neither changes consensus or the payout fee schedule. The public node must receive these changes through a tested, signed release.

## Commit sequence

1. Select balances and mature pool inputs. Inputs in any pending signed payout remain reserved even if the mempool no longer contains that transaction.
2. Construct and sign one transaction. Record its exact bytes, txid, recipients and debit in the ledger snapshot.
3. Validate accounting and pending transaction shape/signatures against the configured network. Write a new file beside `pool.json`, flush it, replace the ledger and flush the parent directory on Unix. Windows uses a flushed file and `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`.
4. Only after durable success submit the transaction to the node. Submission failure retains the debit and signed transaction for retry; it does not create another payment.
5. Reconcile every payout against the active transaction index, including those previously confirmed. After restart or reorganization, resubmit the same bytes/txid when its funding inputs are available. Never refund a signed payout automatically because a transaction or funding input disappeared.

A save error pauses the pool for the lifetime of that process, including errors after rename when commit status can be ambiguous. New pool work and new payouts are refused. Already broadcast transactions can still confirm; pausing cannot revoke them. Node synchronization remains available.

## Files and compatibility

- `pool.json`: existing accounting fields plus `format_version: 2`, pool `owner`, `chain_id`, and a SHA-256 checksum over canonical JSON excluding `checksum`.
- `pool.initialized`: initialization marker bound to the pool owner. Its presence makes a missing ledger an error, not a fresh zero-balance pool.
- `pool.lock`: stable OS-lock file held while the pool is open. Do not remove it while a process may hold it. Process exit releases the lock, not the file.
- `pool.tmp`: uncommitted write; never promoted automatically on startup.

Use a local filesystem with reliable locking, flush and rename semantics. Shared/network filesystem deployments have not been qualified. Backup the ledger and marker together while the pool is stopped, along with the normal node recovery materials.

A legacy ledger without a marker and P1 format-1 ledgers are validated and migrated. Confirmed rows whose signed bytes were discarded become `legacy_confirmed`; before making another payout, the node must recover the exact transaction from the active chain and validate it against the recorded debit. Missing transactions stop payouts for operator reconciliation. Legacy `returned` rows also stop migration: their old automatic refunds may already have funded another payment, and deleting those records would hide the risk. Mandatory financial fields, recipient totals, paid counters, pending inputs and signatures must be consistent. Duplicate JSON keys, corruption, wallet/network mismatch and unsupported formats pause the pool without overwriting the ledger. Old four-field payout rows lack the information required to reconcile recipients and therefore require operator recovery; they are not silently discarded.

The checksum detects accidental corruption, not an attacker able to rewrite both data and checksum. It does not detect replacement with an older valid ledger. A missing ledger AND marker cannot be distinguished from a new deployment. Backups and operator reconciliation remain necessary.

## Confirmation and reorganization policy

The owner approved **10 active-chain confirmations** on 2026-12-16. The CLI defaults to 10 (`DEFAULT_PAYOUT_CONFIRMATIONS`); a positive `--pool-payout-confirmations BLOCKS` overrides it. Embedders still supply `PoolConfig.payout_confirmations` explicitly. Regtest covers the approved threshold as well as shorter 1/3-block fixtures used for reorganization tests. This is a node/pool policy, not a consensus change, finality guarantee or the block-reward maturity setting. Production configuration and binaries must be updated only through the signed-release qualification gate.

| Status | Meaning | Automatic action |
|---|---|---|
| `pending` | No active-chain inclusion; funding inputs are available | Submit the same signed transaction if absent from the mempool |
| `confirming` | In the active chain, below the configured depth | Keep signed bytes and debit; continue checking |
| `confirmed` | At or above depth in the active chain | Keep signed bytes and debit; continue checking forever |
| `held` | No active inclusion and an input is absent/spent, or legacy replay evidence is missing | Keep the committed debt; do not generate a replacement or refund |
| `legacy_confirmed` | Transitional old record without signed bytes | Recover exact active-chain bytes, or pause for reconciliation |

A reorganization can move `confirmed` back to `confirming`, `pending` or `held`. A conflicting spend is not final: it too can be reorganized out. A held payout resumes if the original funding returns, or becomes confirmed again if its old branch wins. Its debit is never applied twice. All recorded signed inputs remain reserved; chained payouts wait for their original parent payment to be restored. An index that does not match the active tip pauses new payouts rather than authorizing a replacement.

The RPC payout rows derive `status` and `confirmations` from the current active chain, even between maintenance cycles; `payout_confirmations_required` exposes the configured threshold. Existing aggregate `paid`/`paid_total` counters retain their compatibility meaning of committed payouts, including pending and held amounts. They must not be presented as exclusively confirmed receipts. Check row status and confirmations for settlement. Client presentation of new states belongs to the compatibility release gate.

There is no automatic deadline after which a held amount is safe to refund. Operator recovery needs proof covering original txids, conflicting spends, any old refunds and replacement payments. Do not edit rows or sign replacements merely to clear a held status.

## Operator recovery

1. Stop the affected pool process. Preserve its logs and copies of all ledger files; do not delete the marker, lock file or balances to force startup.
2. Correct the storage/permissions/capacity problem. Ensure only one process owns this pool datadir and wallet. An I/O error after replacement may leave the new ledger committed; inspect the actual file.
3. Reconcile the candidate ledger with the active chain, payout recipients and signed pending transactions. For each txid establish whether it confirmed, remains pending or has a conflicting spend. Never recreate a pending payout with different inputs merely because it disappeared from the mempool.
4. If recovery from backup is necessary, account for every later payout first. Restoring an old ledger blindly can pay miners twice. There is deliberately no automatic reset or refund-on-parse-error command.
5. Start the qualified new binary with the correct wallet/network. Check `poolstats.accounting_state == "ready"` and `accounting_known == true`; inspect balances and pending txids before exposing mining again. A repeated error remains paused and requires further investigation.

While paused, `poolstats` and `minerstats` return `accounting_state: "paused"`, `accounting_known: false`, an error and null accounting values. Consumers must display unavailable accounting, not coerce null values to zero. Explorer presentation updates belong to client compatibility work.

Do not downgrade a migrated datadir to an older binary: it does not understand these guarantees and can remove the format metadata. The new binary rejects a marked legacy rollback. A planned rollback requires a stopped pool and independently reconciled state, not just replacing the executable.

## Remaining release gates

- P2 operational choice: the owner must select the confirmation depth for release/deployment. Reorganization reconciliation is implemented and tested on private regtest chains. The public node is not upgraded by this source change.
- P3: dust and fee policy acceptance.
- PPLNS share persistence and atomicity between accepted blocks and their pool credits are outside the outgoing-payout transaction boundary.
- Physical power-loss/storage-cache behavior and Windows execution need platform qualification. Process-exit and injected I/O tests do not prove physical power-loss survival.
- Independent financial review and signed release acceptance remain required before public mainnet pool operation.

## Reproduction

Run in an isolated checkout with no live wallet or datadir:

```sh
cargo test --locked -p requant-node --lib pool::
cargo test --locked -p requant-node --test pool
```

Tests use private regtest nodes, synthetic balances and subprocess exits. Failure-injection environment variables are compiled only into unit tests, not release binaries. No live RQT is sent.
