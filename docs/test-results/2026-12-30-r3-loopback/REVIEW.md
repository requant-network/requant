# Review of the bounded R3 rehearsal

Reviewed candidate: `dac9945c6c4a9fc6f56dee142926b016bad4b291`.
Base: `08b42ab1079d8350adb532f91c1e3588b0350f66`.

The parent reviewer inspected the protocol, the complete process harness and
the retained successful run separately from the implementing agent. The final
harness is unchanged from the successful measured source `9891af5`. Remote base
and candidate were rechecked before integration. This is an internal functional
and evidence review, not an external audit or another hardware execution.

No blocking findings within this scoped addition:

- Changes are limited to an opt-in acceptance script and documentation/evidence.
  Node, consensus, transaction, mining and deployment implementation files are
  unchanged. Existing source and binary identities are recorded and enforced.
- All listeners and peer targets are numeric loopback. Fresh directories,
  explicit regtest selection and disabled discovery isolate the experiment.
  No wallet key, public mining endpoint or payment is used.
- Resource watchdog errors fail closed. Process limits are inherited before
  threads start; process cleanup uses only owned `Popen` handles. Setup failures
  are retained, and an existing output directory is refused.
- Recorded fork snapshots show A/B at 7 and C at 5. After reconnection all nodes
  share the height-7 branch and C's old 375999731 confirmed + 375999641 immature
  reward becomes zero. Restart and backup scenarios converge at 9; a new C block
  converges at 10. Full chain hashes, UTXO audit and both payee balances agree.
- All 17 child invocations exited successfully; post-run process inspection
  found none alive. Resource samples remain within the frozen limits. All 23
  files listed in `evidence-sha256.json` were verified while copying the retained
  results into the central launch evidence directory.

The two setup failures and unsuccessful broad baseline precommit gate remain
explicitly documented. The gate lacked pytest/Forge, used system Rust 1.87
against dependencies requiring 1.88, and reported untouched Rust formatting.
It is not represented as a passing full suite. For this test-only change the
relevant Python syntax check and actual bounded process run passed; repeating
unrelated product suites would not improve this scope's evidence.

Verdict: suitable to merge as a local acceptance harness and historical result.
Full R3, signed releases, independent-host recovery and mainnet authorization
remain open as specified in `RESULTS.md`.
