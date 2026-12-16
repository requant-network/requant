# P3 dust, fee and transfer-limit evidence

Date: 2026-12-16. Source: `86186c4f851f29bb1d8ca5731e6b8f1a27ce9212`. Host: macOS aarch64.

**100 passed, 0 failed.** Commands, toolchain versions and SHA-256 log digests are recorded in [manifest.json](manifest.json).

The node suite covers ledger durability, reorganization, pool RPC, storage and relay. New funded tests check pool change of 0/1/999/1000/1001 atoms with the dust filter off/on, exact recipient values and fees, retention of a 999-atom miner credit, 600-input/200-recipient batch admission, preservation of debt beyond the input limit, and confirming/confirmed status at the approved 10-block depth. The CLI suite includes funded online, offline-plan signing and legacy-builder transactions under both relay policies, plus 600/601-input and oversized recipient-batch checks.

The system Rust 1.87 cannot build the current CLI/native-wallet dependency lock because ICU requires at least 1.88. Those tests used an isolated temporary Rust 1.90 installation; dependency locks and the system installation were unchanged. Node tests used Rust 1.87.

## Release boundary

The dust filter remains off. The live public node has not been replaced by this change. GUI workflows, installed applications on each supported OS, signed artifacts, and the public testnet cross-wallet transfer still require the C2/R1/R4 release checks. These results do not authorize mainnet or claim independent audit.
