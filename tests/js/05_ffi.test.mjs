// System-language-agnostic node:ffi & vael:ffi dynamic FFI conformance tests.
import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import { dlopen, types } from "node:ffi";
import vaelFfi from "vael:ffi";

test("node:ffi & vael:ffi expose canonical types and invoke C libc functions", () => {
  strictEqual(types.Int32, "int32");
  strictEqual(types.String, "string");
  strictEqual(vaelFfi.types.Uint64, "uint64");

  const lib = dlopen(null, {
    strlen: { args: [types.String], returns: types.Uint64 },
    abs: { args: [types.Int32], returns: types.Int32 },
    atoi: { args: [types.String], returns: types.Int32 },
  });

  strictEqual(lib.symbols.strlen("vaeljs-ffi"), 10);
  strictEqual(lib.symbols.abs(-123), 123);
  strictEqual(lib.symbols.atoi("9876"), 9876);

  lib.close();
  throws(() => lib.symbols.abs(-1));
});
