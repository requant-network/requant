# Gated dust relay policy

This change prepares `--reject-dust-outputs`. The default remains **off** until every supported sending wallet and pool payout builder has been released with the small-change fix. It is not enabled by this PR and must not be added to production service arguments before that rollout is verified.

With the flag enabled, standalone mempool admission and every member of package admission reject transfer outputs below 1000 atoms. The threshold includes intended small recipient outputs as well as change. Package admission remains atomic. Restored/reorganized pool entries go through the same policy or are removed during revalidation. `getmempoolinfo` reports `reject_dust_outputs` and `dust_threshold` so operators can verify the actual setting.

This is relay/mining policy, not consensus. A valid block containing a smaller output remains accepted. Existing small inputs remain spendable when consolidated into outputs at or above the threshold. No activation height, chain fork, transaction format or minimum-fee consensus change is introduced.

## Rollout gate

1. Release the upstream CLI/pool wallet and the downstream native, Android, web and extension wallets with the patched planners. Confirm all supported callers include discarded change in their reviewed fee. Preserve recovery for existing wallet files.
2. Validate funded testnet/regtest payments with 0, 1, 999, 1000 and 1001 atoms of change. Confirm the recipient amount remains exact and reviewed fee equals actual input-minus-output fee. Test both CLI/offline and GUI signing paths.
3. Confirm package relay, old dust consolidation and valid dust-containing block acceptance. Do not infer wallet readiness from a peer's user-agent string.
4. Once the releases are deployed and confirmed, explicitly add `--reject-dust-outputs` to selected node service arguments in a separate reviewed operational change. Check `getmempoolinfo` and relay failures. Expanding to other nodes remains an operator decision.
5. To roll back relay policy, remove the flag and restart the node. Consensus and confirmed history are unchanged; the pool may need transactions resubmitted.

The source wallet already had the modern payment-plan change threshold, but its legacy `build_transfer` still produced small change. This PR fixes that path too and adds the missing import-cost bounds (131072 KiB memory, six passes, four lanes) before Argon2 allocation. Tests cover both planners and boundary values. The related `requant-wallet`/extension changes must be released before enabling the node flag.


## P3 payout and transaction limits (2026-12-16)

- Pool payouts preserve the exact credited recipient amount. Effective minimum payout is `max(configured_min_payout, 1000)` atoms. Smaller credits remain owed until they reach this threshold; they are never donated to fees. `poolstats` and `minerstats` expose the effective `min_payout_atoms` and the original `configured_min_payout_atoms`.
- Pool change of 1–999 atoms joins the pool transaction fee. Change of 1000 or more creates a change output. The existing base fee formula remains `1000 + 200 * (inputs + recipients + 1)` atoms; discarded change adds at most 999 atoms. Miner recipient amounts are not reduced.
- A payout uses at most the largest 600 eligible inputs and at most 200 recipients. The serialized transaction is checked against the node's 100,000-byte limit before any durable debit. Debt that cannot be covered within the batch remains in the ledger. An operator may need a separately reviewed consolidation for a fragmented pool wallet; this change does not add automatic consolidation or split one miner's debt into partial payments.
- CLI and portable legacy builders now cap inputs at 600, matching the modern builder. Modern multi-recipient plans check total encoded size before signing. Native wallet and extension selection also refuse more than 600 inputs before review/signing. Amount overflow is rejected.
- These are builder/relay safeguards, not new consensus rules. The optional dust filter stays disabled. Source-level and private-regtest checks do not replace installation, GUI/offline workflow and release checks in the rollout gate above.
