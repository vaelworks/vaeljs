# GitHub Actions Workflows (`blood` Branch)

All legacy Rust/Cargo workflows have been removed on the `blood` branch and replaced with Blood-only pipelines:

- **[ci.yml](ci.yml)**: Runs on pushes, pull requests, and manual dispatch across Linux (`amd64`, `arm64`), macOS (`arm64`, `amd64`), and Windows (`amd64`, `arm64`). Installs pinned Blood `0.0.19` via `neotales/blood-lang`, fetches locked `.Blood` dependencies, runs `blood check`, `blood lint`, `blood test`, verifies pinned `rusty_v8` `v158.1.0` archives, and builds + smoke-tests `vjs-lite`.
- **[release.yml](release.yml)**: Tag-only (`v*`) release workflow. Verifies annotated tags, builds & tests across all 6 target platforms, generates `SHA256SUMS.txt`, attests SLSA build provenance, and publishes an immutable GitHub Release.
