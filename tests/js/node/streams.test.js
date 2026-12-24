import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { Readable, PassThrough } from "node:stream";
import { pipeline } from "node:stream/promises";
import { ReadableStream } from "node:stream/web";
import { text as streamText } from "node:stream/consumers";
import { StringDecoder } from "node:string_decoder";

test("node:stream, stream/promises, stream/web, stream/consumers, and string_decoder", async () => {
  const pt = new PassThrough();
  let joined = "";
  pt.on("data", (c) => { joined += c; });
  await pipeline(Readable.from(["x", "y", "z"]), pt);
  strictEqual(joined, "xyz");

  const rs = new ReadableStream({ start(c) { c.enqueue("hi "); c.enqueue("web"); c.close(); } });
  strictEqual(await streamText(rs), "hi web");

  const dec = new StringDecoder("utf8");
  strictEqual(dec.write(new Uint8Array([111, 107])), "ok");
});
