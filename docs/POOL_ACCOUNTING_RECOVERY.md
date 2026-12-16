# Pool payout durability and recovery

## Scope

P1 makes the outgoing payout and miner debit one durable state transition before transaction submission. It does not change consensus, the payout fee schedule, or confirmation/reorganization policy. The public node must receive this change through a tested, signed release.

## Commit sequence

1. Select balances and mature pool inputs. Inputs in any pending signed payout remain reserved even if the mempool no longer contains that transaction.
2. Construct and sign one transaction. Record its exact bytes, txid, recipients and debit in the ledger snapshot.
3. Validate accounting and pending transaction shape/signatures against the configured network. Write a new file beside `pool.json`, flush it, replace the ledger and flush the parent directory on Unix. Windows uses a flushed file and `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`.
4. Only after durable success submit the transaction to the node. Submission failure retains the debit and signed transaction for retry; it does not create another payment.
5. After restart reconcile and resubmit the same bytes/txid when appropriate. Confirmation/refund transitions are saved too. Their chain-policy limitations remain below.

A save error pauses the pool for the lifetime of that process, including errors after rename when commit status can be ambiguous. New pool work and new payouts are refused. Already broadcast transactions can still confirm; pausing cannot revoke them. Node synchronization remains available.

## Files and compatibility

- `pool.json`: existing accounting fields plus `format_version: 1`, pool `owner`, `chain_id`, and a SHA-256 checksum over canonical JSON excluding `checksum`.
- `pool.initialized`: initialization marker bound to the pool owner. Its presence makes a missing ledger an error, not a fresh zero-balance pool.
- `pool.lock`: stable OS-lock file held while the pool is open. Do not remove it while a process may hold it. Process exit releases the lock, not the file.
- `pool.tmp`: uncommitted write; never promoted automatically on startup.

Use a local filesystem with reliable locking, flush and rename semantics. Shared/network filesystem deployments have not been qualified. Backup the ledger and marker together while the pool is stopped, along with the normal node recovery materials.

A legacy ledger without a marker is validated and migrated before accepting work. Mandatory financial fields, recipient totals, paid counters, pending inputs and signatures must be consistent. Duplicate JSON keys, corruption, wallet/network mismatch and unsupported formats pause the pool without overwriting the ledger. Old four-field payout rows lack the information required to reconcile recipients and therefore require operator recovery; they are not silently discarded.

The checksum detects accidental corruption, not an attacker able to rewrite both data and checksum. It does not detect replacement with an older valid ledger. A missing ledger AND marker cannot be distinguished from a new deployment. Backups and operator reconciliation remain necessary.

## Operator recovery

1. Stop the affected pool process. Preserve its logs and copies of all ledger files; do not delete the marker, lock file or balances to force startup.
2. Correct the storage/permissions/capacity problem. Ensure only one process owns this pool datadir and wallet. An I/O error after replacement may leave the new ledger committed; inspect the actual file.
3. Reconcile the candidate ledger with the active chain, payout recipients and signed pending transactions. For each txid establish whether it confirmed, remains pending or has a conflicting spend. Never recreate a pending payout with different inputs merely because it disappeared from the mempool.
4. If recovery from backup is necessary, account for every later payout first. Restoring an old ledger blindly can pay miners twice. There is deliberately no automatic reset or refund-on-parse-error command.
5. Start the qualified new binary with the correct wallet/network. Check `poolstats.accounting_state == "ready"` and `accounting_known == true`; inspect balances and pending txids before exposing mining again. A repeated error remains paused and requires further investigation.

While paused, `poolstats` and `minerstats` return `accounting_state: "paused"`, `accounting_known: false`, an error and null accounting values. Consumers must display unavailable accounting, not coerce null values to zero. Explorer presentation updates belong to client compatibility work.

Do not downgrade a migrated datadir to an older binary: it does not understand these guarantees and can remove the format metadata. The new binary rejects a marked legacy rollback. A planned rollback requires a stopped pool and independently reconciled state, not just replacing the executable.

## Remaining release gates

- P2: choose confirmation depth; retain/reconcile payouts across reorganizations and conflicting spends. Existing first-confirmation/return behavior is unchanged by P1 and is not accepted as a reorg-safe policy.
- P3: dust and fee policy acceptance.
- PPLNS share persistence and atomicity between accepted blocks and their pool credits are outside the outgoing-payout transaction boundary.
- Physical power-loss/storage-cache behavior and Windows execution need platform qualification. Process-exit and injected I/O tests do not prove physical power-loss survival.
- Independent financial review and signed release acceptance remain required before public mainnet pool operation.

## Reproduction

Run in an isolated checkout with no live wallet or datadir:

```sh
cargo test --locked -p requant-node pool::durability_tests
cargo test --locked -p requant-node --test pool
```

Tests use private regtest nodes, synthetic balances and subprocess exits. Failure-injection environment variables are compiled only into unit tests, not release binaries. No live RQT is sent.
