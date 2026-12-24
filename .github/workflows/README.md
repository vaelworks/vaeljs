# GitHub Actions Workflows (`blood` Branch)

All compilation runs on `ubuntu-24.04` runners, and target OS runners (`ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`, `windows-2025`) only download the pre-built binary and execute the portable JS conformance suite (`tests/js/*/*.test.js`):

- **[ci.yml](ci.yml)**:
  - `check-and-unit-tests` (`ubuntu-24.04`): runs `blood check`, `blood lint`, and `blood test` across all Blood packages, plus verifies pinned `rusty_v8` `v158.1.0`.
  - `cross-build` (`ubuntu-24.04`): builds `linux-amd64` natively, cross-builds `linux-arm64` and `macos-arm64` via `zig cc` (`scripts/blood-zig-cc.sh`), and cross-builds `windows-amd64` via `clang` + `lld-link` + `xwin` (`scripts/blood-win-cc.sh`).
  - `e2e` (native OS runners): downloads the pre-built binary and runs `vjs-lite test tests/js/*/*.test.js` with zero compiler/Blood installation on macOS/Windows/Linux-arm64.
- **[release.yml](release.yml)**: Tag-only (`v*`) release pipeline using the same Ubuntu cross-build + native-OS e2e verification flow, followed by `SHA256SUMS.txt`, SLSA build provenance attestation, and immutable GitHub Release publishing.
