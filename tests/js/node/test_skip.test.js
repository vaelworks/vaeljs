import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";
import { platform, arch, WINDOWS, DARWIN, LINUX } from "vael:os";
import nodeOs from "node:os";
import nodeProc from "node:process";

test("vael:os, node:os, and node:process report consistent host platform and arch", () => {
  strictEqual(["linux", "darwin", "windows"].includes(platform), true);
  strictEqual(["amd64", "arm64", "386"].includes(arch), true);
  strictEqual(nodeOs.platform(), nodeProc.platform);
  strictEqual(nodeOs.arch(), nodeProc.arch);
  const nodePlatform = nodeOs.platform();
  const expectedVaelPlatform = nodePlatform === "win32" ? "windows" : nodePlatform;
  strictEqual(platform, expectedVaelPlatform);
  const nodeArch = nodeOs.arch();
  const expectedVaelArch =
    nodeArch === "x64" ? "amd64" : nodeArch === "ia32" ? "386" : nodeArch === "aarch64" ? "arm64" : nodeArch;
  strictEqual(arch, expectedVaelArch);
  strictEqual(Number(WINDOWS) + Number(DARWIN) + Number(LINUX), 1);
  strictEqual(WINDOWS, platform === "windows");
  strictEqual(DARWIN, platform === "darwin");
  strictEqual(LINUX, platform === "linux");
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
