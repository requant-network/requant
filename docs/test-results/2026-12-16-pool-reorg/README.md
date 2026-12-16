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

Final source: `4d4d5886c6233e89cadcb7e114f124eedf70f809`. Later commits add only documentation and retained logs.

- macOS full node suite: **60 passed**, exit 0. [Log](macos-node-suite.log).
- Linux aarch64, Rust 1.87.0: pool unit suite **15 passed** (including P1 regression and 7 P2 cases), existing end-to-end pool integration **1 passed**, exit 0. [Log](linux-pool-suite.log).
- Linux used a clean Git archive, a disposable container, 2 CPUs and 1,536 MiB RAM. Container removed after completion. Image digest, commands and checksums: [manifest.json](manifest.json).
- `git diff --check`: passed. Local checkout paths in logs are replaced with `<checkout>`.

This is self-review and automated qualification. Earlier P1 logs remain historical evidence, not proof of P2 behavior. Windows execution, physical power loss, independent financial audit and public mainnet acceptance are outside this run. The public node remains on its previous binary; no live consensus setting or payout depth was changed.

See [recovery and migration](../../POOL_ACCOUNTING_RECOVERY.md).
