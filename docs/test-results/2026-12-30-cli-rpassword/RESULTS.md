# CLI password-input dependency update

**rpassword 7.3.1 → 7.5.5; release CLI build, two selected existing tests and
four normal PTY flows passed on macOS.** Source commit:
`bd6b3bb4d9419f0cb37fde58334aa7572b110ad3`, based on merged main
`31ac8db2df3df56fd8af90c2bf0781c90a50d8db`. Local date: 2026-12-30,
Asia/Yekaterinburg. This is a separate CLI dependency change, not a new GUI wallet
or extension build.

## Why this version

[GHSA-2p6r-x3vv-xqm2](https://github.com/advisories/GHSA-2p6r-x3vv-xqm2)
reports possible partial password disclosure when terminal input is interrupted.
The GitHub advisory API identifies affected versions through 7.4.0 and first
patched version 7.5.0. Two open repository alerts describe this **one** issue:
[Cargo.lock](https://github.com/requant-network/requant/security/dependabot/1)
and [CLI Cargo.toml](https://github.com/requant-network/requant/security/dependabot/2).
This is a direct runtime dependency used by interactive CLI passphrase prompts,
not a test-only package or dependency of `requantd`.

The first requested pin, 7.5.0, failed to compile on Darwin: its Unix code calls
Linux-specific `libc::__errno_location`. The existing locked libc is 0.2.190.
The original build and two attempted test-compilation failures are retained;
**no tests executed in those failed invocations**. Upstream
[7.5.1](https://github.com/conradkleinespel/rpassword/releases/tag/v7.5.1) fixes
that portability error in
[60ee0718](https://github.com/conradkleinespel/rpassword/commit/60ee07189580c6e4ca2dc6c89990634ab50f0b0e).
The launch coordinator approved **7.5.5** within the same patch series because it
also includes the normal input corrections in
[7.5.2](https://github.com/conradkleinespel/rpassword/releases/tag/v7.5.2)
(Unicode parsing) and
[7.5.5](https://github.com/conradkleinespel/rpassword/releases/tag/v7.5.5)
(terminal restoration). No 8.x migration, local workaround or vendored patch.

## Exact dependency diff

Product changes are limited to `crates/wallet/Cargo.toml` and `Cargo.lock`.
Only one new package/version appears: rpassword 7.5.5. It uses the already-locked
windows-sys 0.61.2, allowing Cargo to remove unused windows-sys 0.48.0,
windows-targets 0.48.5 and seven 0.48.5 architecture packages. Remaining Windows
references lose now-unnecessary version disambiguators. All other retained
package versions and checksums remain identical; see [lock-diff.json](lock-diff.json).

## Validation

- Existing temporary **Rust 1.88**, system Cargo 1.87, release profile, one build
  job. The 211 MiB C3 target was APFS-copied to a separate directory; distinct
  inodes/link counts verified this was not a hardlink setup. The system compiler
  and original qualified target were not changed.
- `cargo build --locked --release -p requant-wallet --bin requant-wallet`:
  **passed in 37.01 seconds**. Only this CLI was built, with the necessary local
  library dependencies; no node/miner processes or transfers were started.
- Existing `keyfile::encrypted_key_files`: **1 passed**, 35 filtered out.
- Existing `wallet::tests::file_roundtrip_watch_copy_and_encryption`: **1 passed**,
  35 filtered out. These are functional file/password checks, not cryptographic
  analysis or performance/security claims.
- Normal offline PTY smoke: Unicode passphrase plus confirmation creates an
  encrypted disposable key; `pubkey` opens it; an incorrect password fails;
  mismatched confirmation fails without creating a key. **4 flows passed**,
  with **6 prompt entries**. ECHO was explicitly off before each input, fixture
  input was absent from terminal output, and full terminal flags matched their
  initial state after all four commands. Children exited 0, 0, 1, 1 as expected;
  test files were removed. [Raw results](pty-results.json),
  [reproducible fixture](normal-pty-smoke.py).
- Original C3 node, wallet and miner SHA256 values remain unchanged. The new
  local CLI SHA256 is
  `ca74bae248b70054332716cdfa80733156298ccf8f6fedf9fe8f7d373af2afc4`.
  [Source/build identity](source-identity.json).

The first PTY fixture sent input immediately upon seeing prompt text and failed
its no-echo assertion. It did not record terminal readiness, so that attempt
does not establish whether ECHO was disabled. The preserved fixture/result are
`attempt-pty-before-readiness.*`. The corrected normal test waits for and records
ECHO-off before typing. This is a test-readiness correction, not a claimed
product bug fix or a reproduction of the advisory. No interrupted-input or
exploit testing was performed.

## Scope and remaining work

The full workspace suite, `scripts/check.py`, C3 mining, public transfers and
cross-platform rebuilds were intentionally not repeated under the coordinator's
explicit scoped-test instruction. The earlier baseline full-gate limitations
remain documented in the R3 report. Windows/Linux compilation and interactive
terminal behavior are not qualified here. No keys or binary release artifacts
are committed; there is no release publication, installed-app replacement,
alert dismissal, production deployment or mainnet change.

At triage, both Dependabot records were still open on default main. This report
records the proposed source fix; alert closure requires merge and GitHub's
subsequent dependency scan. Review and merge are left to the coordinator.
