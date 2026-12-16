# Explorer network compatibility — 2026-12-17

The Explorer now renders the running network on every page, including errors and pool/miner pages. Network details show the chain ID and genesis used by the same node API. Wallet command examples explicitly select that network. Mainnet page fixtures contain no test-coin notice or faucet link; GET/POST faucet requests are refused on a main profile. Test and regtest faucets retain their previous behavior.

Validation on macOS aarch64, Rust 1.90.0:

- Three Explorer unit checks passed, including labels, identifiers, faucet navigation and pool CLI examples for test/regtest/an offline candidate profile.
- The API integration check passed on an actual loopback HTTP regtest node: page identities agree with `/api/info`, and a testnet address is rejected on regtest.
- The faucet integration check passed: successful test transfers, daily limit and restart persistence remain covered.

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p requant-node --lib explorer::
CARGO_BUILD_JOBS=2 cargo test --locked -p requant-node --test api --test faucet
```

Five checks passed, no failures or ignores in the final runs. Two compile errors during the rendering refactor and an old error-message expectation were corrected before these final logs. No public node deployment or live-network transaction was performed. Candidate parameters are fictional test data; `Network::mainnet()` remains unavailable until launch parameters are approved. Full signed-release installation and C2 acceptance remain open.
