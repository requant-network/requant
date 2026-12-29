# Scoped review of the CLI password dependency fix

Candidate: `602e37c24164e8ef5f3be630583d898d2e94fbbb`.
Tested product commit: `bd6b3bb4d9419f0cb37fde58334aa7572b110ad3`.
Base: `31ac8db2df3df56fd8af90c2bf0781c90a50d8db`.

The parent reviewer checked the complete product diff, the report, lockfile
comparison, PTY fixture and retained observations separately from the implementing
agent. No blocking findings within this dependency update.

- The manifest pins rpassword 7.5.5. The lockfile replaces 7.3.1, selects the
  already-present windows-sys 0.61.2 and removes nine unused 0.48 Windows records.
  Other retained versions/checksums are unchanged. There are no edits to node,
  consensus, signing, wallet storage, transport or transaction logic.
- The report explains the published advisory and the 7.5.0 Darwin compilation
  failure; 7.5.5 includes the upstream portability, Unicode and terminal fixes.
  This is an upstream patch-series update, without a local library workaround.
- The CLI release build and two existing password/key-file tests passed. The
  retained PTY run uses the resulting executable and public disposable input.
  It exercises successful Unicode creation/unlock plus wrong-password and
  mismatched-confirmation rejection. Six input events record ECHO off; all four
  child terminal states are restored, with expected exits 0, 0, 1, 1.
- The test waits for terminal readiness before sending input, uses a new
  temporary directory, removes fixtures, and does not send transactions. Its
  initial readiness failure is retained, not mislabeled as a product defect.
- Qualified C3 binaries were preserved. The GUI wallet/extension candidate
  manifests and lockfiles contain neither rpassword nor rtoolbox, so this CLI
  change does not replace or invalidate their separate build inputs.

Merge is appropriate for the narrowly scoped CLI dependency correction.
This review does not certify the full workspace, reproduce the advisory,
qualify Windows/Linux terminal behavior, or authorize a public binary release.
The broader release and mainnet gates in the launch plan remain open.
