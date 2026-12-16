# Mainnet profile and network isolation

Status: preparation, 2026-12-17. **Mainnet is not enabled.** Signature activation
remains deferred at the owner's request. This change does not select a launch
date, fund key, coin type or operators, or change the live testnet.

## Release profile

`MainnetLaunch` in `crates/consensus/src/params.rs` constructs an offline candidate
from an explicit genesis time, target, separate fund owner hash, wallet coin type
and seed endpoints. It uses the existing draft CHAIN.md main parameters: TNet v1,
60-second spacing, 7200-second half-life, 1440/60 epoch/look-back, 100-block
coinbase maturity, proof-of-work limit `2^240 - 1`, existing emission/fund rules,
and existing conditions/contracts/relative-difficulty rules from genesis.
No signature activation height is changed.

`MAINNET_LAUNCH` remains `None`. Both node and wallet CLI report an unconfigured
mainnet and stop before creating storage or keys. Library node startup has the
same gate, so manually labelling a regtest configuration `main` cannot bypass it.
When populated by a reviewed release, startup uses that complete consensus
profile, disables the test faucet and bootstraps from its seeds when discovery
is enabled and no explicit peers were supplied.

Reserved profile settings:

| Setting | Main | Test | Regtest |
| --- | --- | --- | --- |
| Chain domain | `H("requant/chain", "main")` | existing `test` domain | existing `regtest` domain |
| Address prefix | `rq1` | `trq1` | `rqrt1` |
| Default P2P / RPC ports | 9333 / 9334 | 19333 / 19334 | 19444 / 19445 |
| Directory under `--datadir` | `main/` | `test/` | `regtest/` |
| HD path | `m/44'/C'/account'/chain'/index'`, C pending | existing coin type 1 | existing coin type 1 |

The synthetic values in tests, including coin type 777777 and `.example` seeds,
are fixtures only. They are **not assigned or approved production parameters**.
The candidate validator rejects zero time/target, targets above the limit, zero
or known test fund hashes, coin types 0/1 or already-hardened numbers, missing or
duplicate seed endpoints. It does not establish seed reachability, independent
ownership, fund custody or a coin-type registration.

## Storage and balances

Before opening mutable block, accounting, cache or peer files, a node checks
`<datadir>/<network>/network.identity`: network name, chain ID and genesis hash.
A mismatch stops startup without modifying those files. For an older directory
without the marker, the first block record is read with a bounded read and its
checksum/genesis relationship checked before adopting the directory. An empty
block file can be adopted; the existing cache loader independently rejects a
foreign genesis. An unreadable or damaged first legacy record is preserved and
refused instead of being silently truncated during network selection.

This marker prevents accidental reuse of the wrong network folder. It is not a
signature, a protection from someone who can edit local files, a multi-process
lock, or a full audit of all historical blocks. Normal consensus replay and
snapshot validation still apply. It deliberately does not freeze future
signature activation heights. On a mismatch, use the matching network/profile
or restore a verified backup into a separate directory; do not delete the marker
to force foreign data into a chain.

## Wallet compatibility

HD generation, discovery, change, key lookup, offline review and signing use the
network's coin type. Wallet files record `coin_type` and reject a conflicting
path. Old test/regtest/lab files without it retain exactly coin type 1 and their
existing keys. A mainnet file must record its path. Watch-only copies preserve it.
The legacy `hd::key_at` API deliberately remains a test-path helper; other clients
must migrate to the network-aware path in C1 before mainnet releases.

Raw imported private keys are inherently network-agnostic. This change does not
make manually reused secrets independent; fund, mining and pool operators must
create and secure separate mainnet keys for the release.

Both RPC `getinfo` and public `/api/info` expose `chain_id` and `genesis`. The CLI
wallet checks identity once per command before address lookup/submission.
Mainnet requires both fields and the expected network name. Older test nodes may
omit the two new fields, but contradictory fields are rejected on every network.
This catches mistakes; a malicious server can lie about its identity and balances.
It is not a replacement for a trusted/local node or chain verification.

## Remaining launch work

- Approve genesis time/target, existing emission and fund duration, fund address
  and custody, and the permanent wallet coin type. Verify/document any external
  registration before choosing the latter; changing it later changes recovery.
- Obtain reachable seed endpoints from independent operators; two strings do not
  prove operator independence. No testnet endpoints were copied as defaults.
- Populate the release constant only after approval. Rebuild and publish the
  exact profile, genesis hash and compatible signed releases.
- Perform M4 with two independent clean builds/nodes; update the other wallet
  applications/extension, gateway and Explorer in C1. No public binary was deployed
  as part of this preparation.

Results: [M3 checks](test-results/2026-12-17-mainnet-isolation/README.md).
