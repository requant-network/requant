# M1 activation, fork and snapshot evidence

Date: 2026-12-16. Source: `6aef32566a4eec0e4145d7934de393ccbd1d9aa2`. Host: macOS aarch64, isolated Rust 1.90.

**127 passed, 0 failed, 2 ignored** for `cargo test --locked -p requant-consensus -p requant-node`. The ignored cases are the SNOVA near-limit timing benchmark and the ML-DSA external NIST-vector test requiring pinned input files. This is not completion of external-vector, performance or independent cryptographic qualification.

## Evidence

- The new snapshot mismatch regression fails against the preceding main source, proving that cached validation was previously accepted under a different activation schedule. `cache-regression-before.log` is that expected failure; it is not the final result.
- Both existing signature implementations pass the new real-node flow: before/at/after activation; legacy Ed25519 spending; a real shorter/heavier fork from height 9 to 6 across activation at 8; removal of pending/disconnected inactive-signature transactions; preservation of admissible legacy transactions; exact-byte resubmission when the boundary is reached again.
- Restart below activation, persisted pending transactions at H-1, full snapshot restore, pre-activation snapshot plus replayed tail, and full replay from a reconstructed checksummed legacy snapshot produce the expected tip, UTXO audit, index and exact recipients.
- Changing the activation schedule in either direction invalidates the snapshot. Returning to the original schedule replays stored blocks and recovers the original post-activation state instead of retaining cached invalid decisions.
- Unit coverage distinguishes None from Some(0), different heights, unchanged rules with a different verifier thread count, legacy cache format, and conditions/contracts schedules.

Log digests, exact commands and limitations are in [manifest.json](manifest.json). [The readiness specification](../../SIGNATURE_ACTIVATION_READINESS.md) documents compatibility and operator requirements. Public activation remains disabled; the next release must qualify signed binaries, selected-scheme wallet paths and the coordinated rollout.
