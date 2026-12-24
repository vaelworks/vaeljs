#!/usr/bin/env bash
# Portable BLOOD_CC wrapper using `zig cc` for cross-compiling Blood + C shims
# (QuickJS-NG, vaeljs.ffi) on Linux for linux-arm64, macos-arm64, macos-amd64,
# and Windows targets.
#
# Usage:
#   VAEL_ZIG_TARGET=aarch64-macos BLOOD_CC="$PWD/scripts/blood-zig-cc.sh" \
#     blood build pkgs/vjs_lite --target aarch64-apple-darwin -o dist/vjs-lite
set -euo pipefail

target="${VAEL_ZIG_TARGET:?set VAEL_ZIG_TARGET (e.g. aarch64-macos, x86_64-macos, aarch64-linux-gnu.2.31)}"
args=()
skip_next=0
for a in "$@"; do
  if [ "$skip_next" = "1" ]; then
    skip_next=0
    continue
  fi
  case "$a" in
    --) ;;
    -target) skip_next=1 ;;
    --target=*|-march=*|-mcpu=*) ;;
    -Wl,--push-state*|-Wl,--pop-state*|-Wl,-Bstatic|-Wl,-Bdynamic|-Wl,-z,nopack-relative-relocs) ;;
    *)
      args+=("$a")
      ;;
  esac
done

exec zig cc -target "$target" "${args[@]}"
