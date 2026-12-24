import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { platform, arch, isWindows, isMacOS, isLinux } from "vael:os";
import nodeOs from "node:os";
import nodeProc from "node:process";

test("vael:os, node:os, and node:process report consistent host platform and arch", () => {
  strictEqual(["linux", "darwin", "win32"].includes(platform), true);
  strictEqual(["x64", "arm64"].includes(arch), true);
  strictEqual(nodeOs.platform(), platform);
  strictEqual(nodeOs.arch(), arch);
  strictEqual(nodeProc.platform, platform);
  strictEqual(nodeProc.arch, arch);
  strictEqual(Number(isWindows) + Number(isMacOS) + Number(isLinux), 1);
});

test.skip("test.skip never executes body", () => {
  throw new Error("should have been skipped");
});

test.skipIf(true, "test.skipIf(true) never executes body", () => {
  throw new Error("should have been skipped");
});

test.runIf(false, "test.runIf(false) never executes body", () => {
  throw new Error("should have been skipped");
});
