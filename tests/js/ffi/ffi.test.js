import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import { dlopen, types } from "node:ffi";
import vaelFfi from "vael:ffi";
import { isWindows } from "vael:os";

// On Unix, libc symbols live in the process namespace (null).
// On Windows, CRT symbols live in ucrtbase.dll.
const libc = isWindows ? "ucrtbase.dll" : null;

test("node:ffi & vael:ffi expose canonical types and invoke C libc functions", () => {
  strictEqual(types.Int32, "int32");
  strictEqual(types.String, "string");
  strictEqual(vaelFfi.types.Uint64, "uint64");

  const lib = dlopen(libc, {
    strlen: { args: [types.String], returns: types.Uint64 },
    abs: { args: [types.Int32], returns: types.Int32 },
    atoi: { args: [types.String], returns: types.Int32 },
  });

  strictEqual(lib.symbols.strlen(""), 0);
  strictEqual(lib.symbols.strlen("vaeljs-ffi"), 10);
  strictEqual(lib.symbols.abs(0), 0);
  strictEqual(lib.symbols.abs(-123), 123);
  strictEqual(lib.symbols.abs(-2147483647), 2147483647);
  strictEqual(lib.symbols.atoi("9876"), 9876);

  lib.close();
  throws(() => lib.symbols.abs(-1));
});

test("node:ffi rejects void args, unknown types, wrong arg types/counts, and missing symbols", () => {
  const badVoid = dlopen(libc, { abs: { args: [types.Void], returns: types.Int32 } });
  throws(() => badVoid.symbols.abs(1));

  const badType = dlopen(libc, { abs: { args: ["i128"], returns: types.Int32 } });
  throws(() => badType.symbols.abs(1));

  const badMissing = dlopen(libc, { __vael_nonexistent_sym__: { args: [], returns: types.Void } });
  throws(() => badMissing.symbols.__vael_nonexistent_sym__());

  const badLib = dlopen("/nonexistent/path/to/libvael_missing.so", { foo: { args: [], returns: types.Void } });
  throws(() => badLib.symbols.foo());

  const lib = dlopen(libc, {
    strlen: { args: [types.String], returns: types.Uint64 },
    abs: { args: [types.Int32], returns: types.Int32 },
  });
  throws(() => lib.symbols.strlen());
  throws(() => lib.symbols.strlen(12345));
  throws(() => lib.symbols.abs("not-an-int"));
  lib.close();
});
