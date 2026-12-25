// Zero-dependency ESM loader for the VaelJS WASM Playground (`vaeljs_playground.wasm`).
// Works in Node.js, Bun, Deno, and browsers with a minimal WASI preview1 shim.

const ESUCCESS = 0;
const EBADF = 8;
const ENOSYS = 52;

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8");

function fillRandomBytes(target) {
  const cryptoObj = globalThis.crypto;
  if (cryptoObj && typeof cryptoObj.getRandomValues === "function") {
    const MAX_CHUNK = 65536;
    for (let offset = 0; offset < target.length; offset += MAX_CHUNK) {
      const end = Math.min(offset + MAX_CHUNK, target.length);
      cryptoObj.getRandomValues(target.subarray(offset, end));
    }
    return;
  }
  for (let i = 0; i < target.length; i++) {
    target[i] = (Math.random() * 256) | 0;
  }
}

function createWasiShim(getMemory) {
  const view = () => new DataView(getMemory().buffer);
  const bytes = () => new Uint8Array(getMemory().buffer);

  const base = {
    args_get() {
      return ESUCCESS;
    },
    args_sizes_get(argcPtr, argvBufSizePtr) {
      const dv = view();
      dv.setUint32(argcPtr, 0, true);
      dv.setUint32(argvBufSizePtr, 0, true);
      return ESUCCESS;
    },
    environ_get() {
      return ESUCCESS;
    },
    environ_sizes_get(countPtr, bufSizePtr) {
      const dv = view();
      dv.setUint32(countPtr, 0, true);
      dv.setUint32(bufSizePtr, 0, true);
      return ESUCCESS;
    },
    clock_res_get(_clockId, resPtr) {
      view().setBigUint64(resPtr, 1_000_000n, true);
      return ESUCCESS;
    },
    clock_time_get(clockId, _precision, timePtr) {
      let ns;
      if (clockId === 0) {
        // CLOCK_REALTIME
        ns = BigInt(Date.now()) * 1_000_000n;
      } else {
        // CLOCK_MONOTONIC / process clocks
        const ms =
          typeof globalThis.performance?.now === "function"
            ? globalThis.performance.now()
            : Date.now();
        ns = BigInt(Math.trunc(ms * 1_000_000));
      }
      view().setBigUint64(timePtr, ns, true);
      return ESUCCESS;
    },
    random_get(bufPtr, bufLen) {
      const mem = bytes();
      fillRandomBytes(mem.subarray(bufPtr, bufPtr + bufLen));
      return ESUCCESS;
    },
    fd_write(_fd, iovsPtr, iovsLen, nwrittenPtr) {
      const dv = view();
      let total = 0;
      for (let i = 0; i < iovsLen; i++) {
        const len = dv.getUint32(iovsPtr + i * 8 + 4, true);
        total += len;
      }
      dv.setUint32(nwrittenPtr, total, true);
      return ESUCCESS;
    },
    fd_read(_fd, _iovsPtr, _iovsLen, nreadPtr) {
      view().setUint32(nreadPtr, 0, true);
      return EBADF;
    },
    fd_close() {
      return ESUCCESS;
    },
    fd_seek(_fd, _offset, _whence, newOffsetPtr) {
      view().setBigUint64(newOffsetPtr, 0n, true);
      return EBADF;
    },
    fd_fdstat_get() {
      return EBADF;
    },
    fd_fdstat_set_flags() {
      return EBADF;
    },
    fd_prestat_get() {
      return EBADF;
    },
    fd_prestat_dir_name() {
      return EBADF;
    },
    fd_filestat_get() {
      return EBADF;
    },
    path_open() {
      return EBADF;
    },
    path_filestat_get() {
      return EBADF;
    },
    poll_oneoff() {
      return ENOSYS;
    },
    sched_yield() {
      return ESUCCESS;
    },
    proc_exit(code) {
      throw new Error(`WASI proc_exit(${code})`);
    },
  };

  return new Proxy(base, {
    get(target, prop) {
      if (prop in target) {
        return target[prop];
      }
      return () => ENOSYS;
    },
  });
}

async function readDefaultWasmBytes() {
  const wasmUrl = new URL("./dist/vaeljs_playground.wasm", import.meta.url);
  if (typeof globalThis.Deno?.readFile === "function") {
    return await globalThis.Deno.readFile(wasmUrl);
  }
  const { readFile } = await import("node:fs/promises");
  return await readFile(wasmUrl);
}

/**
 * Load and instantiate the VaelJS QuickJS-NG WASM playground.
 *
 * @param {Uint8Array | ArrayBuffer | ArrayBufferView | WebAssembly.Module} [wasmSource]
 *   Optional WASM binary or precompiled `WebAssembly.Module`. When omitted, loads
 *   `./dist/vaeljs_playground.wasm` relative to this module (Node.js / Bun / Deno).
 * @returns {Promise<{
 *   info(): object,
 *   evalScript(code: string): object,
 *   evalModule(code: string): object,
 *   runPlayground(request: string | object): object,
 *   dispose(): void,
 * }>}
 */
export async function loadPlayground(wasmSource) {
  let wasmModule;
  if (wasmSource instanceof WebAssembly.Module) {
    wasmModule = wasmSource;
  } else {
    let bytes;
    if (wasmSource == null) {
      bytes = await readDefaultWasmBytes();
    } else if (wasmSource instanceof ArrayBuffer) {
      bytes = new Uint8Array(wasmSource);
    } else if (ArrayBuffer.isView(wasmSource)) {
      bytes = new Uint8Array(
        wasmSource.buffer,
        wasmSource.byteOffset,
        wasmSource.byteLength
      );
    } else {
      throw new TypeError(
        "loadPlayground expects a Uint8Array, ArrayBuffer, WebAssembly.Module, or undefined"
      );
    }
    wasmModule = await WebAssembly.compile(bytes);
  }

  let memory = null;
  const wasiShim = createWasiShim(() => {
    if (!memory) {
      throw new Error("WASM linear memory not initialized");
    }
    return memory;
  });

  const instance = await WebAssembly.instantiate(wasmModule, {
    wasi_snapshot_preview1: wasiShim,
  });

  const exports = instance.exports;
  memory = exports.memory;
  if (!memory) {
    throw new Error("WASM module does not export linear memory");
  }

  if (typeof exports._initialize === "function") {
    exports._initialize();
  }

  let disposed = false;

  function ensureAlive() {
    if (disposed) {
      throw new Error("Playground instance has been disposed");
    }
  }

  function readLastJson(byteLen) {
    const ptr = exports.playground_result_ptr();
    const len = byteLen ?? exports.playground_result_len();
    if (!ptr || len === 0) {
      throw new Error("Empty result returned from WASM playground");
    }
    const slice = new Uint8Array(memory.buffer, ptr, len);
    return JSON.parse(textDecoder.decode(slice));
  }

  function withUtf8Buffer(str, fn) {
    const encoded = textEncoder.encode(str);
    const ptr = exports.playground_alloc(encoded.byteLength);
    if (!ptr && encoded.byteLength > 0) {
      throw new Error("WASM playground_alloc failed");
    }
    try {
      if (encoded.byteLength > 0) {
        new Uint8Array(memory.buffer, ptr, encoded.byteLength).set(encoded);
      }
      return fn(ptr, encoded.byteLength);
    } finally {
      if (ptr) {
        exports.playground_free(ptr);
      }
    }
  }

  return {
    info() {
      ensureAlive();
      const len = exports.playground_info();
      return readLastJson(len);
    },

    evalScript(code) {
      ensureAlive();
      const len = withUtf8Buffer(String(code), (ptr, n) =>
        exports.playground_eval(ptr, n, 0)
      );
      return readLastJson(len);
    },

    evalModule(code) {
      ensureAlive();
      const len = withUtf8Buffer(String(code), (ptr, n) =>
        exports.playground_eval(ptr, n, 1)
      );
      return readLastJson(len);
    },

    runPlayground(request) {
      ensureAlive();
      const payload =
        typeof request === "string" ? request : JSON.stringify(request);
      const len = withUtf8Buffer(payload, (ptr, n) =>
        exports.run_playground(ptr, n)
      );
      return readLastJson(len);
    },

    dispose() {
      disposed = true;
      memory = null;
    },
  };
}
