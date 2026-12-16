# P2 payout reorganization qualification — 2026-12-16

## Scope and contract

Payout state follows the current active chain on every maintenance cycle and before creating a new payment. Signed bytes survive confirmation; a reorganization can replay only that transaction. Missing or conflicting funding holds the debit rather than refunding it. Confirmation depth is a positive, explicit operator setting, not consensus finality. The owner has been asked to choose the deployment threshold; that choice and deployment remain open.

The fixture uses real regtest proof-of-work blocks, signatures, transaction acceptance, index updates and UTXOs. It starts with two recipients owed 10,000 and 20,000 atoms. Each check distinguishes committed debt from actual active-chain outputs. No live wallet is used.

| Scenario | Required outcome |
|---|---|
| Reorganization below depth and after confirmation | Current RPC status loses confirmation immediately; same bytes/txid are replayed after restart, with one debit and one active-chain payment |
| Conflicting spend on a stronger branch | Original payout becomes held; no automatic refund or replacement; old branch can return without a second debit |
| Funding block removed | Amount remains held and resumes when the original funding branch returns |
| Chained payouts | Child waits for its exact parent; no replacement parent or child is created |
| Process exit after persisted reorganization, before ledger update | Stale confirmed ledger is reconciled from the recovered active chain, then replayed once |
| Legacy confirmation without bytes | Recover the exact active transaction before further payouts; missing history or old returned rows require operator reconciliation |
| Index/policy failures | Stale index or zero confirmation depth cannot authorize a payment |
| P1 regression | Existing durable-write/process-exit tests remain valid; old refund expectation is replaced by held debt |

## Execution

Commands, final source SHA and results will be recorded after the final run. Earlier P1 logs remain historical evidence, not proof of P2 behavior. Windows execution, physical power loss, independent financial audit and public mainnet acceptance are outside this run.

See [recovery and migration](../../POOL_ACCOUNTING_RECOVERY.md).
