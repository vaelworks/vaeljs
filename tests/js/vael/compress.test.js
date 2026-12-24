import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import { lz4Compress, lz4Decompress } from "vael:compress";

test("vael:compress lz4Compress/lz4Decompress round-trip repetitive, empty, and UTF-8 data", () => {
  const repeated = "vaeljs-blood-compression-".repeat(200);
  const comp = lz4Compress(repeated);
  strictEqual(comp instanceof Uint8Array, true);
  strictEqual(comp.length < repeated.length, true);

  const restored = new TextDecoder().decode(lz4Decompress(comp));
  strictEqual(restored, repeated);

  // Empty payload round-trip
  const emptyOut = lz4Decompress(lz4Compress(new Uint8Array(0)));
  strictEqual(emptyOut.length, 0);

  // Corrupt LZ4 frame rejected cleanly
  throws(() => lz4Decompress(new Uint8Array([0x00, 0x01, 0x02, 0x03, 0x04])));
});
