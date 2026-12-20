# Import attributes: `with { type: "json" | "text" | "bytes" }`

Both runtimes accept the TC39 import-attribute bag `with { type: ... }` with
exactly three type values, in static imports, re-exports, and dynamic
`import()`:

```js
import cfg from "./config.json" with { type: "json" };
import txt from "./README.md" with { type: "text" };
import raw from "./icon.png" with { type: "bytes" };

const data = await import("./data.txt", { with: { type: "text" } });
const mod = await import("./data.json", { with: { type: "json" } });
```

`vjs` (V8) and `vjs-lite` (QuickJS-NG) implement the same policy from the
shared `vaeljs-module-policy` crate (`validate_attributes` in
`import_attr.rs`), so the accepted forms, default exports, caching, and error
codes below are identical on both engines. The engines differ only in
mechanism: V8 loads through `deno_core`'s native `Json`/`Text`/`Bytes` module
types, while Lite synthesizes a text module or a host-built native module
(`loader.rs`), so a typed load never aliases a script import of the same file.

## Exported values

Every typed module has exactly one export, `default`:

| `type` | `default` export |
| --- | --- |
| `"json"` | The parsed JSON value. `__proto__` is an ordinary own key; duplicate keys are accepted (last wins, as in `JSON.parse`); a leading UTF-8 BOM is stripped. Trailing commas and other invalid JSON fail with a `SyntaxError`. Nesting is capped at depth 256. |
| `"text"` | The file decoded as UTF-8. Bytes that are not valid UTF-8 fail closed. |
| `"bytes"` | A `Uint8Array` of the raw bytes. No UTF-8 requirement. |

Repeated imports of the same specifier with the same type return the same
module instance (the JSON value is shared and mutable, as with any module
namespace default). A typed import of a file does not affect the script import
of the same file: `import text from "./mod.js" with { type: "text" }` returns
its source as text while `import "./mod.js"` still executes it.

JSON and bytes values are built by the host with the engine's native parser /
typed-array constructor, never by evaluating source that looks up the mutable
`JSON.parse` or `Uint8Array` globals, so replacing those globals cannot hijack
an attribute module. Typed imports are ordinary reads: local, `npm:`, locked
remote, and virtual-filesystem sources go through the same permission and
remote-loading gates as script imports, and every typed body is capped at
16 MiB (`MAX_ATTRIBUTE_MODULE_BYTES`; larger bodies fail with
`ERR_IMPORT_ATTRIBUTE_UNSUPPORTED`).

## Rules

- **`.json` requires the attribute.** Importing a `.json` file without
  `with { type: "json" }` fails with `ERR_IMPORT_ATTRIBUTE_MISSING`, and JSON
  is never executed as JavaScript. A remote body whose `Content-Type` is JSON
  (`application/json`, `text/json`, or any `*+json` media type,
  case-insensitively) likewise fails untyped and cannot run as script.
- **`type: "json"` is restricted.** Locally it applies only to `.json` files.
  For remote bodies, a JSON content type is accepted on any path; a `.json`
  path is accepted when the content type is absent or is neither HTML nor
  JavaScript. Applying `json` to a non-JSON local file (e.g. `./mod.js`)
  fails with `ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE`.
- **Only `type` may appear, and only once.** Any other attribute key — even
  alongside a valid `type` — fails closed, as do a duplicated `type` and, on
  Lite, a non-string attribute value. An empty bag (`with {}`) is untyped.
- **Type values are case-sensitive and closed.** `"JSON"` is not `"json"`, and
  unsupported types such as `"css"` or `"wasm"` fail with
  `ERR_IMPORT_ATTRIBUTE_UNSUPPORTED` on both engines.
- **Built-in and host specifiers reject attributes.** `vael:*`, `node:*`, and
  the internal `vael-host-native:` / `vael-npm-cjs:` schemes (matched
  case-insensitively) refuse any `type` with
  `ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE`.
- **Mismatched content fails closed.** Invalid UTF-8 for `text`/`json`, and
  invalid JSON for `json` (error code `SyntaxError`), reject the import
  instead of coercing the data.

| Failure | Error code in the message |
| --- | --- |
| `.json` (or JSON content type) imported without `with { type: "json" }` | `ERR_IMPORT_ATTRIBUTE_MISSING` |
| `type` does not match the file/content, or attribute on `vael:`/`node:`/host specifier | `ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE` |
| Unknown attribute key, unknown/`"css"`/`"wasm"` type value, duplicate `type`, body over 16 MiB | `ERR_IMPORT_ATTRIBUTE_UNSUPPORTED` |
| Malformed JSON body | `SyntaxError` |
