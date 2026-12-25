#!/usr/bin/env bash
# Build temporal_capi (zoneinfo64) as a static library archive for pkgs/v8.
#
# Usage:
#   ./scripts/build-temporal-capi.sh [--force]
#
# Environment variables:
#   TEMPORAL_CAPI_VERSION  Crate version to build (default: 0.2.3)
#   OUT_FILE               Destination archive path (default: <repo>/pkgs/v8/lib/libtemporal_capi.a)
#   TARGET                 Optional Cargo target triple (fallback: CARGO_BUILD_TARGET)
#   FORCE                  Set to 1 to rebuild even if OUT_FILE already exists
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: build-temporal-capi.sh [--force]

Builds the temporal_capi static library (with feature "zoneinfo64") via a
temporary Cargo wrapper crate and installs it atomically to OUT_FILE.

Options:
  -f, --force   Rebuild even if OUT_FILE already exists and is non-empty.
  -h, --help    Show this help message and exit.

Environment:
  TEMPORAL_CAPI_VERSION  Pinned crates.io version (default: 0.2.3)
  OUT_FILE               Output archive path (default: <repo>/pkgs/v8/lib/libtemporal_capi.a)
  TARGET                 Optional Rust target triple (fallback: CARGO_BUILD_TARGET)
  FORCE                  Set to 1 to force rebuild (same as --force)
EOF
}

FORCE="${FORCE:-0}"
while [[ $# -gt 0 ]]; do
  case "$1" in
    -f|--force)
      FORCE=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TEMPORAL_CAPI_VERSION="${TEMPORAL_CAPI_VERSION:-0.2.3}"
OUT_FILE="${OUT_FILE:-${REPO_ROOT}/pkgs/v8/lib/libtemporal_capi.a}"
TARGET="${TARGET:-${CARGO_BUILD_TARGET:-}}"

if [[ "$FORCE" != "1" && -s "$OUT_FILE" ]]; then
  echo "temporal_capi already exists at ${OUT_FILE}; skipping build (pass --force or FORCE=1 to rebuild)."
  exit 0
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is not installed or not on PATH; install Rust/Cargo to build temporal_capi ${TEMPORAL_CAPI_VERSION}." >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
TMP_OUT=""
cleanup() {
  rm -rf "${TMP_DIR:-}" "${TMP_OUT:-}"
}
trap cleanup EXIT

mkdir -p "${TMP_DIR}/src"

cat > "${TMP_DIR}/Cargo.toml" <<EOF
[package]
name = "temporal_capi_staticlib"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
name = "temporal_capi"
crate-type = ["staticlib"]

[dependencies]
temporal_capi = { version = "=${TEMPORAL_CAPI_VERSION}", features = ["zoneinfo64"] }
EOF

cat > "${TMP_DIR}/src/lib.rs" <<'EOF'
#[allow(unused_extern_crates)]
pub extern crate temporal_capi;
EOF

TARGET_DIR="${TMP_DIR}/target"
CARGO_ARGS=(
  build
  --release
  --manifest-path "${TMP_DIR}/Cargo.toml"
  --target-dir "${TARGET_DIR}"
)

if [[ -n "$TARGET" ]]; then
  CARGO_ARGS+=(--target "$TARGET")
  RELEASE_DIR="${TARGET_DIR}/${TARGET}/release"
  echo "Building temporal_capi ${TEMPORAL_CAPI_VERSION} (zoneinfo64) for target ${TARGET}..."
else
  RELEASE_DIR="${TARGET_DIR}/release"
  echo "Building temporal_capi ${TEMPORAL_CAPI_VERSION} (zoneinfo64) for host target..."
fi

cargo "${CARGO_ARGS[@]}"

if [[ -f "${RELEASE_DIR}/libtemporal_capi.a" ]]; then
  BUILT_ARCHIVE="${RELEASE_DIR}/libtemporal_capi.a"
elif [[ -f "${RELEASE_DIR}/temporal_capi.lib" ]]; then
  BUILT_ARCHIVE="${RELEASE_DIR}/temporal_capi.lib"
else
  echo "error: built archive not found in ${RELEASE_DIR} (checked libtemporal_capi.a and temporal_capi.lib)." >&2
  exit 1
fi

OUT_DIR="$(dirname "$OUT_FILE")"
mkdir -p "$OUT_DIR"

TMP_OUT="$(mktemp "${OUT_DIR}/.temporal_capi.XXXXXX")"
cp "$BUILT_ARCHIVE" "$TMP_OUT"
mv -f "$TMP_OUT" "$OUT_FILE"
TMP_OUT=""

echo "Installed temporal_capi ${TEMPORAL_CAPI_VERSION} static library to ${OUT_FILE}."
