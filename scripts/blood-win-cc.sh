#!/usr/bin/env bash
# Cross-compiler BLOOD_CC wrapper for building Windows MSVC targets on Linux
# using `clang` + `lld-link` + `xwin` (Microsoft CRT & Windows SDK sysroot).
#
# Expected environment:
#   XWIN_DIR: path to xwin splat directory (containing crt/ and sdk/)
#   VAEL_WIN_ARCH: x86_64 (default) or aarch64
set -euo pipefail

xwin="${XWIN_DIR:?set XWIN_DIR to xwin splat directory}"
arch="${VAEL_WIN_ARCH:-x86_64}"
if [ "$arch" = "aarch64" ]; then
  lib_arch="arm64"
else
  lib_arch="x86_64"
fi

is_compile_only=0
for a in "$@"; do
  if [ "$a" = "-c" ]; then
    is_compile_only=1
    break
  fi
done

if [ "$is_compile_only" = "1" ]; then
  exec clang \
    -isystem "${xwin}/crt/include" \
    -isystem "${xwin}/sdk/include/ucrt" \
    -isystem "${xwin}/sdk/include/um" \
    -isystem "${xwin}/sdk/include/shared" \
    "$@"
else
  exec clang \
    -fuse-ld=lld-link \
    "-Wl,-libpath:${xwin}/crt/lib/${lib_arch}" \
    "-Wl,-libpath:${xwin}/sdk/lib/ucrt/${lib_arch}" \
    "-Wl,-libpath:${xwin}/sdk/lib/um/${lib_arch}" \
    "$@"
fi
