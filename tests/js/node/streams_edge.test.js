import { test } from "vael:test";
import { strictEqual, deepStrictEqual } from "node:assert/strict";
import { ReadableStream, TransformStream } from "node:stream/web";
import { json as streamJson, arrayBuffer as streamArrayBuffer } from "node:stream/consumers";
import { StringDecoder } from "node:string_decoder";

test("TransformStream transforms chunks and stream/consumers json & arrayBuffer work", async () => {
  const ts = new TransformStream({
    transform(chunk, ctrl) {
      ctrl.enqueue(String(chunk).toUpperCase());
    },
  });
  const writer = ts.writable.getWriter();
  await writer.write("hello");
  await writer.write(" world");
  await writer.close();

  const reader = ts.readable.getReader();
  const out = [];
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    out.push(value);
  }
  deepStrictEqual(out, ["HELLO", " WORLD"]);

  const jsonStream = new ReadableStream({
    start(c) {
      c.enqueue('{"ok":');
      c.enqueue("true}");
      c.close();
    },
  });
  deepStrictEqual(await streamJson(jsonStream), { ok: true });

  const binStream = new ReadableStream({ start(c) { c.enqueue("abc"); c.close(); } });
  const ab = await streamArrayBuffer(binStream);
  strictEqual(ab.byteLength, 3);

  const dec = new StringDecoder("utf8");
  strictEqual(dec.end(new Uint8Array([33])), "!");
  strictEqual(dec.end(), "");
});
