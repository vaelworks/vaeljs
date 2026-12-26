import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import os from "node:os";
import tty from "node:tty";
import dns from "node:dns";
import fs from "node:fs";
import path from "node:path";

test("node:os reports real hostname, homedir, tmpdir, and cpu count", () => {
  strictEqual(os.hostname().length > 0, true);
  strictEqual(os.tmpdir().length > 0, true);
  strictEqual(os.cpus().length >= 1, true);
  strictEqual(os.availableParallelism() >= 1, true);
});

test("node:tty isatty returns boolean for standard fds", () => {
  strictEqual(typeof tty.isatty(0), "boolean");
  strictEqual(typeof tty.isatty(1), "boolean");
  strictEqual(tty.isatty(-1), false);
});

test("node:dns resolves localhost via real getaddrinfo and rejects invalid hostnames", async () => {
  const res = await dns.promises.lookup("localhost");
  strictEqual(res.address === "127.0.0.1" || res.address === "::1", true);
  strictEqual(res.family === 4 || res.family === 6, true);

  let rejected = false;
  try { await dns.promises.lookup(""); } catch { rejected = true; }
  strictEqual(rejected, true);
});

test("node:fs statSync, readdirSync, copyFileSync, renameSync, and rmSync work on real filesystem", () => {
  const dir = path.join(os.tmpdir(), "vaeljs-fs-test-" + Math.floor(Math.random() * 1e9));
  fs.mkdirSync(dir);
  const f1 = path.join(dir, "a.txt");
  const f2 = path.join(dir, "b.txt");
  const f3 = path.join(dir, "c.txt");
  try {
    fs.writeFileSync(f1, "hello-fs");
    const st = fs.statSync(f1);
    strictEqual(st.isFile(), true);
    strictEqual(st.isDirectory(), false);
    strictEqual(st.size, 8);

    fs.copyFileSync(f1, f2);
    strictEqual(fs.readFileSync(f2, "utf8"), "hello-fs");

    fs.renameSync(f2, f3);
    strictEqual(fs.existsSync(f2), false);
    strictEqual(fs.readFileSync(f3, "utf8"), "hello-fs");

    const entries = fs.readdirSync(dir);
    strictEqual(entries.includes("a.txt"), true);
    strictEqual(entries.includes("c.txt"), true);

    fs.unlinkSync(f3);
    strictEqual(fs.existsSync(f3), false);
    throws(() => fs.statSync(f3));
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
  strictEqual(fs.existsSync(dir), false);
});
