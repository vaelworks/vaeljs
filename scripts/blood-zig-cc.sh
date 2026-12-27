#!/usr/bin/env bash
# Portable BLOOD_CC wrapper using `zig cc` for cross-compiling Blood + C shims
# (QuickJS-NG, vaeljs.ffi) on Linux for linux-arm64, linux-x64-musl,
# linux-arm64-musl, macos-arm64, macos-x64, and Windows targets.
# For linux-musl targets Blood is invoked with the matching `-gnu` --target
# triple (Blood's own musl triple requires a host musl sysroot via
# BLOOD_MUSL_SYSROOT); VAEL_ZIG_TARGET carries the real musl target and Zig
# produces fully static musl binaries (no libc.so / ld-musl dependency).
#
# Usage:
#   VAEL_ZIG_TARGET=aarch64-macos BLOOD_CC="$PWD/scripts/blood-zig-cc.sh" \
#     blood build pkgs/vjs_lite --target aarch64-apple-darwin -o dist/vjs-lite
#
# x86_64-macos workarounds (Blood 0.0.19 + Zig Mach-O cross-compile on Linux):
#   1. Translates `-march=x86-64-v*` to Zig's `-mcpu=x86_64_v*` so AVX2 intrinsics
#      in Blood's std.crypto.sha256 compile without backend legalization crashes.
#   2. Rewrites cross-TU `@.fn_<hash>` references inside `@.lsite_*`/`@.site_*`
#      trap-metadata subtraction expressions to a local TU stub (`"<unknown>"`),
#      because Mach-O x86_64 forbids X86_64_RELOC_SUBTRACTOR against undefined
#      external symbols (unlike ELF, COFF, and Mach-O arm64). Normal execution,
#      `@.loc_*` file:line info, and non-subtraction `@.fn_*` refs are untouched.
#   3. Appends an ad-hoc SHA-256 `LC_CODE_SIGNATURE` via `scripts/macho-adhoc-sign.py`
#      after linking, because Zig's Mach-O linker omits `LC_CODE_SIGNATURE` on
#      x86_64-macos and Blood otherwise tries to invoke `/usr/bin/codesign`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
target="${VAEL_ZIG_TARGET:?set VAEL_ZIG_TARGET (e.g. aarch64-macos, x86_64-macos, aarch64-linux-gnu.2.31)}"
args=()
skip_next=0
is_compile_only=0
out_file=""
expect_out=0
tmp_ll=""

cleanup() {
  if [ -n "$tmp_ll" ]; then
    rm -f "$tmp_ll"
  fi
}
trap cleanup EXIT

for a in "$@"; do
  if [ "$skip_next" = "1" ]; then
    skip_next=0
    continue
  fi
  if [ "$expect_out" = "1" ]; then
    out_file="$a"
    expect_out=0
    args+=("$a")
    continue
  fi
  case "$a" in
    --) ;;
    -target) skip_next=1 ;;
    --target=*|-mcpu=*) ;;
    -c|-S|-E)
      is_compile_only=1
      args+=("$a")
      ;;
    -o)
      expect_out=1
      args+=("$a")
      ;;
    -o*)
      out_file="${a#-o}"
      args+=("$a")
      ;;
    -march=x86-64-v*)
      if [[ "$target" == x86_64-* ]]; then
        cpu="${a#-march=}"
        args+=("-mcpu=${cpu//-/_}")
      fi
      ;;
    -march=*) ;;
    -Wl,-z,pack-relative-relocs)
      # Zig's musl linker rejects `-z pack-relative-relocs` (glibc/ld extension);
      # dropping it is ABI-safe (just loses reloc packing). Scoped to musl so
      # linux-arm64/macos targets keep their existing flags verbatim.
      if [[ "$target" != *-linux-musl* ]]; then
        args+=("$a")
      fi
      ;;
    -Wl,--push-state*|-Wl,--pop-state*|-Wl,-Bstatic|-Wl,-Bdynamic|-Wl,-z,nopack-relative-relocs) ;;
    *.ll)
      if [[ "$target" == x86_64-macos* ]] && [ -f "$a" ] && grep -q 'sub (i64 ptrtoint (ptr @\.fn_' "$a"; then
        tmp_ll="$(mktemp "${TMPDIR:-/tmp}/blood-x64-macos-XXXXXX.ll")"
        awk '
          /^@\.fn_[0-9a-f]+ = external / {
            ext[$1] = 1
            print
            next
          }
          /^@\.(lsite|site)_/ && /sub \(i64 ptrtoint \(ptr @\.fn_[0-9a-f]+ to i64\)/ {
            if (match($0, /ptr @\.fn_[0-9a-f]+ to i64/)) {
              sym = substr($0, RSTART + 4, RLENGTH - 11)
              if (sym in ext) {
                $0 = substr($0, 1, RSTART - 1) "ptr @.fn_macos_x64_stub to i64" substr($0, RSTART + RLENGTH)
                used = 1
              }
            }
          }
          { print }
          END {
            if (used) {
              print "@.fn_macos_x64_stub = private unnamed_addr constant [10 x i8] c\"<unknown>\\00\", align 1"
            }
          }
        ' "$a" > "$tmp_ll"
        args+=("$tmp_ll")
      else
        args+=("$a")
      fi
      ;;
    *)
      args+=("$a")
      ;;
  esac
done

if [[ "$target" == x86_64-macos* ]] && [ "$is_compile_only" = "0" ] && [ -n "$out_file" ]; then
  zig cc -target "$target" "${args[@]}"
  if [ -f "$out_file" ]; then
    python3 "${SCRIPT_DIR}/macho-adhoc-sign.py" "$out_file"
  fi
elif [ -n "$tmp_ll" ]; then
  zig cc -target "$target" "${args[@]}"
else
  exec zig cc -target "$target" "${args[@]}"
fi
