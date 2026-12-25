#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "${SCRIPT_DIR}/../.." && pwd)"
QJS_DIR="${REPO_ROOT}/pkgs/quickjs/vendor/quickjs"
OUT_DIR="${SCRIPT_DIR}/dist"
OUT_WASM="${OUT_DIR}/vaeljs_playground.wasm"

if ! command -v zig >/dev/null 2>&1; then
    echo "error: zig compiler not found in PATH" >&2
    exit 1
fi

mkdir -p "${OUT_DIR}"

zig cc \
    -target wasm32-wasi \
    -mexec-model=reactor \
    -std=c11 \
    -O2 \
    -I"${QJS_DIR}" \
    -D_GNU_SOURCE \
    -D_WASI_EMULATED_SIGNAL \
    -D_WASI_EMULATED_PROCESS_CLOCKS \
    -Wno-implicit-const-int-float-conversion \
    -Wno-sign-compare \
    -Wno-unused-parameter \
    -Wl,-z,stack-size=4194304 \
    -Wl,--export=playground_alloc \
    -Wl,--export=playground_free \
    -Wl,--export=playground_info \
    -Wl,--export=playground_eval \
    -Wl,--export=run_playground \
    -Wl,--export=playground_result_ptr \
    -Wl,--export=playground_result_len \
    -o "${OUT_WASM}" \
    "${QJS_DIR}/quickjs.c" \
    "${QJS_DIR}/libregexp.c" \
    "${QJS_DIR}/libunicode.c" \
    "${QJS_DIR}/dtoa.c" \
    "${SCRIPT_DIR}/playground_wasm.c" \
    -lwasi-emulated-signal \
    -lwasi-emulated-process-clocks

SIZE_BYTES="$(wc -c < "${OUT_WASM}" | tr -d ' ')"
echo "Built ${OUT_WASM} (${SIZE_BYTES} bytes)"
