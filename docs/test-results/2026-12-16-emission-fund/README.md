# M2 — emission and fund checks, 2026-12-16

Result: **68 passed, 0 failed, 2 ignored**, macOS arm64, Rust 1.90.0.
Six new acceptance/regression tests; the rest are the existing consensus suite.
No production code, monetary parameters, deployment or signature activation was
changed. The test log is `macos-consensus.log`; file hashes and base commit are
recorded in `manifest.json`.

Command (with Rust 1.90.0 on PATH):

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p requant-consensus
python3 docs/test-results/2026-12-16-emission-fund/projection.py
```

Coverage:

- First subsidy, integer rounding, inclusive real fund end height, tail threshold
  and continued tail after the curve parameter S is exceeded.
- Every scheduled reward and mandatory payment through height 2,097,153, compared
  at five checkpoints to fixed independently calculated Python integer vectors.
- Regtest: a one-atom fund underpayment or wrong owner is rejected without changing
  tip, issuance or UTXOs, even with a valid fee-paying spend earlier in the block.
- The required fund amount may be split across outputs. Fees go to the miner on
  both sides of sunset and do not inflate supply. Voluntary fund payment after
  sunset remains valid.
- Fund coinbase spend before maturity is rejected; the same signed spend succeeds
  at maturity. Unclaimed subsidy is not carried into the next reward.
- Reorganization across sunset removes orphaned fund outputs, undoes a fund spend
  and leaves exactly the active-chain entitlement. Snapshot restoration and full
  block replay agree on tip, scheduled issuance, fund UTXOs and the entire UTXO
  audit hash/value/count.

Limits:

- The two existing ignored tests are the near-limit SNOVA timing benchmark and
  the externally supplied pinned NIST ML-DSA vectors. Neither is an M2 money test.
  Signature activation work remains deferred.
- Real block scenarios use the short existing regtest window (last fund height 8);
  real-height 2,097,152 coverage is arithmetic, not millions of mined blocks.
- No real funds, public mining, external keys, platform release qualification or
  independently operated node was used. Fund custody/mainnet approval remains open.
