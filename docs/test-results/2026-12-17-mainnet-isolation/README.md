# M3 — mainnet preparation and network isolation, 2026-12-17

The final macOS arm64 / Rust 1.90.0 run reported **188 passed, 0 failed,
2 ignored**. Of the 188, **3 external integrations returned early** because
`BITCOIND`, `NILE_KEY` and `NILE_STAKER_KEY` were absent. This is **185 executed
local checks**, not evidence of Bitcoin/TRON integration. The two ignored tests
are the existing external NIST signature vectors and near-limit signature timing
benchmark. No external transaction or public node deployment was performed.

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p requant-consensus -p requant-node -p requant-wallet
```

The full output is `macos-full.log`. Twelve new tests passed, with additional
identity assertions in the existing public API test:

- Mainnet candidate parameters, chain/genesis/address separation, default ports,
  explicit rejection of incomplete/test launch parameters.
- Both node CLI and library startup reject unconfigured mainnet before writing
  data; wallet CLI refuses to create mainnet keys before configuration.
- New storage marker refuses wrong chain/genesis without altering accounting or
  block files; legacy adoption checks the first record read-only; malformed
  legacy input is preserved and refused.
- Real regtest node restart preserves RPC identity; a foreign genesis cannot
  reuse its folder. A foreign P2P frame is rejected by network magic.
- Public API exposes chain ID and genesis. Mainnet client identity requires both;
  legacy test servers may omit them but may not contradict the selected network.
- Identical backup entropy derives separate main candidate keys while restoring
  exactly the old test path. Wallet files reject foreign network/path metadata.
- Offline candidate payment review/signing uses the selected path/domain and
  rejects verification under the test chain.

The existing local suite also exercised funds, dust/fees, pool ledger failures,
reorganizations, snapshots, node synchronization, CLI transfers, recovery and
payment channels. Signature activation settings were not changed.

Limitations: mainnet is release-gated (`MAINNET_LAUNCH = None`). Candidate values
are synthetic and offline; no public mainnet block was mined. The storage marker
is accidental-misconfiguration protection, not tamper-proof storage. Other wallet
applications and extension still require C1 migration. Independent operator
rehearsal, public parameters, signed releases and platform qualification remain
open. See `docs/MAINNET_PROFILE_READINESS.md`.
