# Existing signature activation: M1 readiness

Status: implementation qualification in private fixtures, not a decision to activate either scheme. Public testnet constants remain `None`; no mainnet profile or live activation height is introduced here. The owner still needs to select ML-DSA-44, SNOVA-I-K, or both for the release.

## Existing rules and compatibility

`Network.ml_dsa_height` and `Network.snova_height` are independent. `chain::check_activation` applies the configured schedule to each candidate block. Setting `Some(H)` permits that signature at heights `>= H`; `None` rejects its use. Existing Ed25519 spending remains supported.

| Node/profile | Before H | At/after H | Compatibility consequence |
|---|---|---|---|
| Current testnet, signature height `None` | Rejects the signature | Still rejects it | Does not follow a branch containing these spends |
| Coordinated profile with `Some(H)` | Rejects the signature | Checks and accepts valid spends | All validators intended to follow this branch must have matching rules |
| Independent new mainnet | Defined by its own genesis/profile | Defined by its own rules | Requires its own reproducible parameters and matching clients |

Changing `None` to `Some(H)` expands the accepted transaction set relative to the current testnet profile. Merely choosing a height is **not a backward-compatible softfork of those installed rules**. This matrix is based on the source profiles and integration tests, not on running every historic released binary. The rollout must pin actual versions and verify their compatibility under R2/R4 before selecting a public height. A separate compatible deployment design would need its own specification and evidence.

Funding an opaque key hash is not the same as being allowed to spend it: the private tests fund the signature owner before activation, then check the spending boundary. Client address handling, recovery and protection against sending to unsupported destinations remain C1/C2 release work.

## Mempool, forks and restart

- Mempool admission uses the **next candidate block**. A tip at `H-1` can admit a transaction for block H; a tip at `H-2` cannot.
- If a shorter, heavier branch moves the tip below that boundary, pending signature transactions and those disconnected from blocks must not remain admissible. Valid Ed25519 transactions may remain.
- Once the next candidate reaches H again, the same signed bytes can be resubmitted. Transactions discarded while inactive are not promised automatic future resubmission.
- Restart must preserve the same admissibility decision. A pre-activation snapshot plus replayed tail, and full replay, must reproduce the same chain tip, UTXO audit, indexed transactions and recipient values.

The new node integration fixtures exercise this with real loopback nodes for each scheme. A private target half-life of 60 seconds makes a shorter, higher-work fork inexpensive to produce; public network difficulty is unchanged. The fixtures use the supported signing domain with small private work parameters, no peer discovery, no public funds and no user keys.

## Fixed cache hazard

Previously, `Chain::restore` checked chain ID and genesis but did not bind cached `Valid`/`Invalid` decisions or UTXOs to the transfer/signature activation schedule. A node changing that schedule could trust validation performed under different rules. A regression reproduced this mismatch before the fix.

The local cache now has:

- outer node snapshot magic `RQSNAP02`;
- inner chain snapshot magic `RQCHAIN2`, followed by chain ID and an activation fingerprint;
- a fingerprint tagged `requant/snapshot/activation-v1`, covering chain ID, `conditions_height`, `contracts_height`, and the presence flag plus height for ML-DSA and SNOVA. `None` and `Some(0)` are distinct.

A different schedule or legacy format rejects the cache and invokes existing block-file replay. The first restart after upgrading from the old cache format therefore requires replay and can take longer. Block files, transaction encoding, chain IDs and signature rules are unchanged. The fixture reconstructs a checksummed legacy snapshot and verifies recovery from the unchanged block file. Changing the schedule in either direction also forces replay, so stale valid **and invalid** decisions are not reused.

This fingerprint is specifically for the transfer/signature schedule. It is not a fingerprint of all consensus implementation code, PoW parameters or emission rules. Bump its domain version if the meaning of its cached validation changes. Stored-block replay still uses the existing trusted-storage path: it rechecks transaction signatures, activation, header context and spends, but does not redo the previously verified PoW claim or wall-clock check. Full independent PoW/consensus qualification remains R2/R4. The snapshot checksum detects accidental damage; it is not protection against an attacker rewriting local state and its checksum.

## Release decisions and remaining work

1. Select the scheme(s), legacy-spending policy and whether the target is coordinated testnet activation or a new mainnet from genesis.
2. Pin old/new node, pool, miner, wallet, gateway and Explorer versions. Validate actual released binaries, including any mixed-signature path if both schemes are selected.
3. Agree genesis UTC, initial target, emission/fund parameters, public fund ownership, independent initial nodes and the release activation schedule. Do not copy test keys or choose an arbitrary live height.
4. Complete C1/C2 wallet address, review/fee/size and backup-recovery qualification for the selected signature; these tests do not certify every wallet path.
5. Qualify signed artifacts, back up datadirs and accounting, then perform the coordinated rollout. Check replay, height/tip, UTXOs/index and pool accounting before admitting new work. Changing a schedule backwards can make existing blocks invalid; it is not a supported casual downgrade or rollback procedure.
6. Enable the agreed rule only after those checks and an explicit launch decision. This change leaves both public activation constants disabled.
