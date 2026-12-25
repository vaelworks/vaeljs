import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import zlib from "node:zlib";

test("node:zlib gzip/gunzip, deflate/inflate, deflateRaw/inflateRaw round-trip & compress", () => {
  const sample = "vaeljs-zlib-compression-test-".repeat(150);

  const gz = zlib.gzipSync(sample);
  strictEqual(gz[0], 0x1f);
  strictEqual(gz[1], 0x8b);
  strictEqual(gz.length < sample.length / 2, true);
  strictEqual(new TextDecoder().decode(zlib.gunzipSync(gz)), sample);

  const zl = zlib.deflateSync(sample);
  strictEqual(zl.length < sample.length / 2, true);
  strictEqual(new TextDecoder().decode(zlib.inflateSync(zl)), sample);

  const raw = zlib.deflateRawSync(sample);
  strictEqual(raw.length < sample.length / 2, true);
  strictEqual(new TextDecoder().decode(zlib.inflateRawSync(raw)), sample);

  // Corrupt gzip & zlib streams rejected cleanly
  throws(() => zlib.gunzipSync(new Uint8Array([0x1f, 0x8b, 0x00, 0x01])));
  throws(() => zlib.inflateSync(new Uint8Array([0x78, 0x9c, 0xff, 0xff])));
});

test("node:zlib brotliDecompressSync decodes RFC 7932 Brotli frames", () => {
  // Valid RFC 7932 Brotli frame for "hello"
  const brHello = new Uint8Array([0x0b, 0x02, 0x80, 0x68, 0x65, 0x6c, 0x6c, 0x6f, 0x03]);
  strictEqual(new TextDecoder().decode(zlib.brotliDecompressSync(brHello)), "hello");
  throws(() => zlib.brotliDecompressSync(new Uint8Array([0xff, 0xff, 0xff])));
});
