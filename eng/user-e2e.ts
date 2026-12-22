// Cross-platform automated end-to-end user-acceptance suite for `vjs` and
// `vjs-lite`. Exercises real user workflows from fresh temporary workspaces:
// CLI ergonomics, TypeScript stripping, default-deny `Vael.permissions`,
// `--env-file`, `vael.jsonc` workspaces/imports/tasks, `test` runner, import
// attributes, `vael:*` stdlib, `node:*` compat, `types` generation, non-TTY
// REPL exit behavior, V8-only `vael:http` + `vael:db`, and optional
// `vaeljs-examples` / live npm checks.
//
// Run with either engine:
//   ./target/debug/vjs --allow-all eng/user-e2e.ts
//   ./target/debug/vjs-lite --allow-all eng/user-e2e.ts

import process from "node:process";
import { exec } from "vael:exec";
import {
  isDirSync,
  isFileSync,
  mkdirSync,
  mkdtempSync,
  readTextFileSync,
  realpathSync,
  rmSync,
  statSync,
  writeFileSync,
  writeTextFileSync,
} from "vael:fs";
import { WINDOWS } from "vael:os";
import { get as getEnv } from "vael:os/env";
import { basename, DELIMITER, dirname, join, resolve } from "vael:path";

type EngineTarget = "vjs" | "lite";
type EngineSelection = "both" | EngineTarget;

export interface CliOptions {
  vjsPath: string;
  litePath: string;
  engine: EngineSelection;
  examplesDir?: string;
  liveNet: boolean;
  help: boolean;
}

interface ExecResult {
  code: number | null;
  stdout: string;
  stderr: string;
  timedOut: boolean;
}

interface ScenarioOutcome {
  id: number;
  label: string;
  status: "pass" | "fail" | "skip";
  durationMs: number;
  detail?: string;
}

interface EngineContext {
  engine: EngineTarget;
  label: string;
  binary: string;
}

// Strip ambient permission/runtime override variables so every child invocation
// observes clean default-deny behavior regardless of the caller's environment.
const SANDBOX_ENV_REMOVE: readonly string[] = [
  "VAELJS_ALLOW_ALL",
  "VAELJS_ALLOW_FS",
  "VAELJS_ALLOW_ENV",
  "VAELJS_ALLOW_NET",
  "VAELJS_ALLOW_RUN",
  "VAELJS_ALLOW_FFI",
  "VAELJS_ALLOW_NATIVE",
  "VAELJS_ALLOW_SYS",
  "VAELJS_ALLOW_REMOTE",
  "VAELJS_ALLOW_SCRIPTS",
  "VAELJS_DENY_ALL",
  "VAELJS_DENY_FS",
  "VAELJS_DENY_ENV",
  "VAELJS_DENY_NET",
  "VAELJS_DENY_RUN",
  "VAELJS_DENY_FFI",
  "VAELJS_DENY_NATIVE",
  "VAELJS_DENY_SYS",
  "VAELJS_PERMISSIONS",
  "VAELJS_POLICY",
  "VAELJS_NODE_GLOBALS",
];

const DEFAULT_TIMEOUT_MS = 60_000;

const USAGE = `Usage: <vjs|vjs-lite> --allow-all eng/user-e2e.ts [options]

Options:
  --vjs <path>           Path to vjs binary (default: ./target/debug/vjs${WINDOWS ? ".exe" : ""})
  --lite <path>          Path to vjs-lite binary (default: ./target/debug/vjs-lite${WINDOWS ? ".exe" : ""})
  --engine <both|vjs|lite>  Engine(s) to test (default: both)
  --examples-dir <path>  Optional vaeljs-examples checkout directory
  --live-net             Also run live npm registry add/install/remove checks (default: false)
  -h, --help             Show this help and exit 0`;

/** Parse CLI arguments for `eng/user-e2e.ts`. */
export function parseArgs(argv: readonly string[]): CliOptions {
  const opts: CliOptions = {
    vjsPath: WINDOWS ? "./target/debug/vjs.exe" : "./target/debug/vjs",
    litePath: WINDOWS ? "./target/debug/vjs-lite.exe" : "./target/debug/vjs-lite",
    engine: "both",
    liveNet: false,
    help: false,
  };

  const takeValue = (flag: string, inline: string | undefined, i: number): [string, number] => {
    if (inline !== undefined) {
      if (inline.length === 0) throw new Error(`${flag} requires a non-empty value`);
      return [inline, i];
    }
    const next = argv[i + 1];
    if (next === undefined || next.length === 0) {
      throw new Error(`${flag} requires a value`);
    }
    return [next, i + 1];
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const eq = arg.startsWith("--") ? arg.indexOf("=") : -1;
    const flag = eq > 0 ? arg.slice(0, eq) : arg;
    const inline = eq > 0 ? arg.slice(eq + 1) : undefined;

    switch (flag) {
      case "--vjs": {
        const [val, next] = takeValue(flag, inline, i);
        opts.vjsPath = val;
        i = next;
        break;
      }
      case "--lite": {
        const [val, next] = takeValue(flag, inline, i);
        opts.litePath = val;
        i = next;
        break;
      }
      case "--engine": {
        const [val, next] = takeValue(flag, inline, i);
        if (val !== "both" && val !== "vjs" && val !== "lite") {
          throw new Error(`--engine must be one of both|vjs|lite, got '${val}'`);
        }
        opts.engine = val;
        i = next;
        break;
      }
      case "--examples-dir": {
        const [val, next] = takeValue(flag, inline, i);
        opts.examplesDir = val;
        i = next;
        break;
      }
      case "--live-net":
        if (inline !== undefined) {
          throw new Error(`--live-net does not accept a value`);
        }
        opts.liveNet = true;
        break;
      case "-h":
      case "--help":
        opts.help = true;
        break;
      default:
        throw new Error(`unknown option: ${arg}`);
    }
  }
  return opts;
}

/** Resolve a binary path, checking Windows `.exe` fallback and normalizing to an absolute path. */
function resolveBinary(rawPath: string): string {
  let candidate = rawPath;
  if (!isFileSync(candidate) && isFileSync(`${candidate}.exe`)) {
    candidate = `${candidate}.exe`;
  }
  return resolve(candidate);
}

/** Prepend `dir` to the inherited PATH using the platform delimiter. */
function withPrependedPath(dir: string, extra?: Record<string, string | undefined>): Record<string, string | undefined> {
  const current = getEnv("PATH") ?? "";
  const nextPath = current.length > 0 ? `${dir}${DELIMITER}${current}` : dir;
  return {
    ...(extra ?? {}),
    PATH: nextPath,
  };
}

/** Execute a CLI binary cleanly in a given working directory with isolated permissions env. */
async function runCli(
  binary: string,
  args: readonly string[],
  options: {
    cwd?: string;
    env?: Record<string, string | undefined>;
    stdin?: "inherit" | "piped" | "null" | Uint8Array;
    timeoutMs?: number;
  } = {},
): Promise<ExecResult> {
  const envRemove = options.env
    ? SANDBOX_ENV_REMOVE.filter((key) => !(key in options.env!))
    : SANDBOX_ENV_REMOVE;
  const out = await exec(binary, [...args], {
    cwd: options.cwd,
    env: options.env,
    envRemove,
    stdin: options.stdin ?? "null",
    timeoutMs: options.timeoutMs ?? DEFAULT_TIMEOUT_MS,
  });
  return {
    code: out.code,
    stdout: out.text(),
    stderr: out.errorText(),
    timedOut: out.timedOut,
  };
}

function assert(cond: unknown, msg: string): void {
  if (!cond) throw new Error(msg);
}

function assertEq<T>(actual: T, expected: T, label: string): void {
  if (!Object.is(actual, expected)) {
    throw new Error(`${label}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

function assertIncludes(haystack: string, needle: string, label: string): void {
  if (!haystack.includes(needle)) {
    throw new Error(`${label}: expected output to include ${JSON.stringify(needle)}; got:\n${haystack}`);
  }
}

function assertNotIncludes(haystack: string, needle: string, label: string): void {
  if (haystack.includes(needle)) {
    throw new Error(`${label}: output must NOT include ${JSON.stringify(needle)}; got:\n${haystack}`);
  }
}

function formatResultDiag(res: ExecResult): string {
  return `code=${res.code}, timedOut=${res.timedOut}\nstdout: ${res.stdout.trim()}\nstderr: ${res.stderr.trim()}`;
}

function assertExit(res: ExecResult, expectedCode: number, label: string): void {
  if (res.timedOut) {
    throw new Error(`${label}: timed out (${formatResultDiag(res)})`);
  }
  if (res.code !== expectedCode) {
    throw new Error(`${label}: expected exit ${expectedCode}, ${formatResultDiag(res)}`);
  }
}

function assertNonZero(res: ExecResult, label: string): void {
  if (res.timedOut) {
    throw new Error(`${label}: timed out (${formatResultDiag(res)})`);
  }
  if (res.code === 0 || res.code === null) {
    throw new Error(`${label}: expected non-zero exit, ${formatResultDiag(res)}`);
  }
}

/** Create a fresh temp workspace and guarantee recursive cleanup via `try/finally`. */
async function withTempWorkspace<T>(prefix: string, fn: (ws: string) => Promise<T>): Promise<T> {
  const rawWs = mkdtempSync({ prefix });
  try {
    let ws = realpathSync(rawWs);
    // Strip Windows verbatim prefixes (`\\?\C:\...` -> `C:\...`,
    // `\\?\UNC\server\share\...` -> `\\server\share\...`) so CLI permission
    // flags (`--allow-fs=...@tree:<ws>`) pass guest-selector validation while
    // avoiding Windows 8.3 short `%TEMP%` names (e.g. `RUNNER~1`).
    if (WINDOWS) {
      if (ws.startsWith("\\\\?\\UNC\\")) {
        ws = "\\\\" + ws.slice(8);
      } else if (ws.startsWith("\\\\?\\")) {
        const stripped = ws.slice(4);
        if (/^[A-Za-z]:\\/.test(stripped)) {
          ws = stripped;
        }
      }
    }
    return await fn(ws);
  } finally {
    try {
      rmSync(rawWs, { recursive: true });
    } catch {
      // Best-effort cleanup if a handle lingered briefly on Windows.
    }
  }
}

/** Quote a path or executable token safely for `vael.jsonc` task scripts across OSes. */
function quoteTaskToken(token: string): string {
  return `"${token.replaceAll('"', '\\"')}"`;
}

// ---------------------------------------------------------------------------
// Scenarios 1..12
// ---------------------------------------------------------------------------

async function scenario1VersionAndHelp(ctx: EngineContext): Promise<void> {
  const expectedProg = ctx.engine === "vjs" ? "vjs" : "vjs-lite";

  const ver = await runCli(ctx.binary, ["--version"]);
  assertExit(ver, 0, "--version");
  assertIncludes(ver.stdout, `${expectedProg} `, "--version stdout");

  const help = await runCli(ctx.binary, ["--help"]);
  assertExit(help, 0, "--help");
  assertIncludes(help.stdout, "Usage:", "--help stdout");
  assertIncludes(help.stdout, "--allow-all", "--help options");

  const testHelp = await runCli(ctx.binary, ["test", "--help"]);
  assertExit(testHelp, 0, "test --help");
  assertIncludes(testHelp.stdout, "Usage:", "test --help stdout");

  const tasksHelp = await runCli(ctx.binary, ["tasks", "--help"]);
  assertExit(tasksHelp, 0, "tasks --help");
  assertIncludes(tasksHelp.stdout, "tasks", "tasks --help stdout");
  assertIncludes(tasksHelp.stdout, "Usage:", "tasks --help usage");

  const typesHelp = await runCli(ctx.binary, ["types", "--help"]);
  assertExit(typesHelp, 0, "types --help");
  assertIncludes(typesHelp.stdout, "types", "types --help stdout");
  assertIncludes(typesHelp.stdout, "--out-dir", "types --help options");

  const badFlag = await runCli(ctx.binary, ["--unknown-e2e-flag-xyz"]);
  assertExit(badFlag, 2, "unknown flag");
  assertIncludes(badFlag.stderr.toLowerCase(), "unknown", "unknown flag stderr");
  assertIncludes(badFlag.stderr, "--help", "unknown flag hint");
}

async function scenario2EvalAndTypeScript(ctx: EngineContext): Promise<void> {
  const jsEval = await runCli(ctx.binary, ["-e", "console.log(2 + 2)"]);
  assertExit(jsEval, 0, "JS eval");
  assertEq(jsEval.stdout.trim(), "4", "JS eval output");

  const evalArgs = await runCli(ctx.binary, [
    "--allow-sys=read",
    "-e",
    "import process from 'node:process'; console.log(JSON.stringify(process.argv.slice(2)))",
    "--",
    "--alpha",
    "beta",
  ]);
  assertExit(evalArgs, 0, "eval trailing args");
  assertEq(evalArgs.stdout.trim(), '["--alpha","beta"]', "eval process.argv");

  await withTempWorkspace("vaeljs-e2e-s2-", async (ws) => {
    const tsFile = join(ws, "app.ts");
    const mtsFile = join(ws, "mod.mts");

    writeTextFileSync(
      mtsFile,
      `export interface Greeting { readonly prefix: string; }
export type Label = string;
export function formatGreeting(g: Greeting, name: Label): string {
  return \`\${g.prefix}:\${name}\`;
}
`,
    );
    writeTextFileSync(
      tsFile,
      `import process from "node:process";
import { formatGreeting, type Greeting } from "./mod.mts";

const g = { prefix: "hello" } as const satisfies Greeting;
console.log(JSON.stringify({
  msg: formatGreeting(g, "ts"),
  args: process.argv.slice(2),
}));
`,
    );

    const tsRun = await runCli(
      ctx.binary,
      [`--allow-fs=read@tree:${ws}`, "--allow-sys=read", tsFile, "--first", "second"],
      { cwd: ws },
    );
    assertExit(tsRun, 0, ".ts + .mts execution");
    const parsed = JSON.parse(tsRun.stdout.trim()) as { msg: string; args: string[] };
    assertEq(parsed.msg, "hello:ts", "TS greeting");
    assertEq(JSON.stringify(parsed.args), '["--first","second"]', "file process.argv");
  });
}

async function scenario3Permissions(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s3-", async (ws) => {
    const secretFile = join(ws, "secret.txt");
    const outFile = join(ws, "out.txt");
    const readNodeScript = join(ws, "read_node.ts");
    const readVaelScript = join(ws, "read_vael.ts");
    const envScript = join(ws, "env_check.ts");
    const writeScript = join(ws, "write_check.ts");
    const runScript = join(ws, "run_check.ts");
    const apiScript = join(ws, "perm_api.ts");

    writeTextFileSync(secretFile, "top-secret-42");

    // Reading a file outside entry fails cleanly without fs:read permission
    // and never reports a misleading SyntaxError.
    writeTextFileSync(
      readNodeScript,
      `import { readFileSync } from "node:fs";
console.log(readFileSync(${JSON.stringify(secretFile)}, "utf8"));
`,
    );
    const nodeReadDenied = await runCli(ctx.binary, [readNodeScript], { cwd: ws });
    assertNonZero(nodeReadDenied, "node:fs read without permission");
    assertIncludes(nodeReadDenied.stderr.toLowerCase(), "permission denied", "node:fs read denied msg");
    assertNotIncludes(nodeReadDenied.stderr, "SyntaxError", "node:fs read must not throw SyntaxError");

    const nodeReadAllowed = await runCli(
      ctx.binary,
      [`--allow-fs=read@tree:${ws}`, readNodeScript],
      { cwd: ws },
    );
    assertExit(nodeReadAllowed, 0, "node:fs read with --allow-fs=read@tree");
    assertEq(nodeReadAllowed.stdout.trim(), "top-secret-42", "node:fs read output");

    writeTextFileSync(
      readVaelScript,
      `import { readTextFileSync } from "vael:fs";
try {
  console.log(readTextFileSync(${JSON.stringify(secretFile)}));
} catch (err) {
  const e = err as { code?: string; message?: string };
  console.error("CODE=" + String(e.code) + " MSG=" + String(e.message));
  throw err;
}
`,
    );
    const vaelReadDenied = await runCli(ctx.binary, [readVaelScript], { cwd: ws });
    assertNonZero(vaelReadDenied, "vael:fs read without permission");
    assertIncludes(vaelReadDenied.stderr, "VAEL_PERMISSION_DENIED", "vael:fs read denied code");
    assertIncludes(vaelReadDenied.stderr, "Permission denied: fs:read", "vael:fs read denied msg");
    assertNotIncludes(vaelReadDenied.stderr, "Filesystem operation failed", "vael:fs read must not emit generic message");
    assertNotIncludes(vaelReadDenied.stderr, "SyntaxError", "vael:fs read must not throw SyntaxError");

    // Env access without --allow-env fails cleanly; succeeds with --allow-env=read@key:MY_KEY.
    writeTextFileSync(
      envScript,
      `import { get } from "vael:os/env";
console.log(get("MY_KEY"));
`,
    );
    const envDenied = await runCli(ctx.binary, [envScript], {
      cwd: ws,
      env: { MY_KEY: "env-val-99" },
    });
    assertNonZero(envDenied, "env read without --allow-env");
    assertIncludes(envDenied.stderr.toLowerCase(), "permission denied", "env denied stderr");

    const envAllowed = await runCli(
      ctx.binary,
      ["--allow-env=read@key:MY_KEY", envScript],
      { cwd: ws, env: { MY_KEY: "env-val-99" } },
    );
    assertExit(envAllowed, 0, "env read with --allow-env=read@key:MY_KEY");
    assertEq(envAllowed.stdout.trim(), "env-val-99", "env read output");

    // Write without --allow-fs=write fails; succeeds with --allow-fs=write@tree:<ws>.
    writeTextFileSync(
      writeScript,
      `import { writeFileSync } from "node:fs";
writeFileSync(${JSON.stringify(outFile)}, "written-ok", "utf8");
console.log("wrote");
`,
    );
    const writeDenied = await runCli(ctx.binary, [writeScript], { cwd: ws });
    assertNonZero(writeDenied, "fs write without permission");
    assertIncludes(writeDenied.stderr.toLowerCase(), "permission denied", "fs write denied msg");

    const writeAllowed = await runCli(
      ctx.binary,
      [`--allow-fs=write@tree:${ws}`, writeScript],
      { cwd: ws },
    );
    assertExit(writeAllowed, 0, "fs write with --allow-fs=write@tree");
    assertEq(readTextFileSync(outFile), "written-ok", "written file content");

    // Subprocess spawn without --allow-run fails with run:spawn; succeeds with --allow-run (+ fs:read) and --allow-all.
    writeTextFileSync(
      runScript,
      `import { execSync } from "vael:exec";
const out = execSync(${JSON.stringify(ctx.binary)}, ["--version"]).validate();
console.log(out.text().trim());
`,
    );
    const runDenied = await runCli(
      ctx.binary,
      ["--allow-fs=read", runScript],
      { cwd: ws },
    );
    assertNonZero(runDenied, "exec without --allow-run");
    assertIncludes(runDenied.stderr.toLowerCase(), "permission denied", "exec denied msg");
    assertIncludes(runDenied.stderr, "run:spawn", "exec denied run:spawn");

    const runScoped = await runCli(
      ctx.binary,
      ["--allow-run", "--allow-fs=read", runScript],
      { cwd: ws },
    );
    assertExit(runScoped, 0, "exec with --allow-run + fs:read");
    assertIncludes(runScoped.stdout, "0.0.", "exec --version scoped output");

    const runAllowed = await runCli(ctx.binary, ["--allow-all", runScript], { cwd: ws });
    assertExit(runAllowed, 0, "exec with --allow-all");
    assertIncludes(runAllowed.stdout, "0.0.", "exec --version output");

    // Vael.permissions querySync / revokeSync / lock
    writeTextFileSync(
      apiScript,
      `import { get } from "vael:os/env";
const q1 = Vael.permissions.querySync({ domain: "env", verb: "read", target: "key:MY_KEY" });
if (q1.state !== "granted") throw new Error("expected granted, got " + q1.state);

const r1 = Vael.permissions.revokeSync({ domain: "env", verb: "read", target: "key:MY_KEY" });
if (r1.state !== "denied") throw new Error("expected denied after revoke, got " + r1.state);

const q2 = Vael.permissions.querySync({ domain: "env", verb: "read", target: "key:MY_KEY" });
if (q2.state !== "denied") throw new Error("expected denied query, got " + q2.state);

let threwEnv = false;
try {
  get("MY_KEY");
} catch {
  threwEnv = true;
}
if (!threwEnv) throw new Error("expected get(MY_KEY) to fail after revokeSync");

Vael.permissions.lock();
if (!Vael.permissions.isLocked()) throw new Error("expected isLocked() === true");

let threwLock = false;
try {
  Vael.permissions.on("env:read", () => true);
} catch {
  threwLock = true;
}
if (!threwLock) throw new Error("expected permissions.on() to throw after lock()");
console.log("perm-api-ok");
`,
    );
    const apiRes = await runCli(
      ctx.binary,
      ["--allow-env=read@key:MY_KEY", apiScript],
      { cwd: ws, env: { MY_KEY: "abc" } },
    );
    assertExit(apiRes, 0, "Vael.permissions querySync/revokeSync/lock");
    assertEq(apiRes.stdout.trim(), "perm-api-ok", "Vael.permissions output");
  });
}

async function scenario4EnvFiles(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s4-", async (ws) => {
    const envPath = join(ws, ".env");
    const missingPath = join(ws, "missing.env");
    const scriptPath = join(ws, "read_env.ts");

    writeTextFileSync(envPath, "DOTENV_SAMPLE=loaded-from-dotenv\n");
    writeTextFileSync(
      scriptPath,
      `import { get } from "vael:os/env";
console.log(get("DOTENV_SAMPLE") ?? "unset");
`,
    );

    const loaded = await runCli(
      ctx.binary,
      ["--allow-env=read@key:DOTENV_SAMPLE", `--env-file=${envPath}`, scriptPath],
      { cwd: ws },
    );
    assertExit(loaded, 0, "required --env-file=.env");
    assertEq(loaded.stdout.trim(), "loaded-from-dotenv", "loaded env value");

    const missingRequired = await runCli(
      ctx.binary,
      ["--allow-env=read@key:DOTENV_SAMPLE", `--env-file=${missingPath}`, scriptPath],
      { cwd: ws },
    );
    assertNonZero(missingRequired, "missing required --env-file");

    const missingOptional = await runCli(
      ctx.binary,
      ["--allow-env=read@key:DOTENV_SAMPLE", `--env-file=${missingPath}?`, scriptPath],
      { cwd: ws },
    );
    assertExit(missingOptional, 0, "missing optional --env-file=missing.env?");
    assertEq(missingOptional.stdout.trim(), "unset", "optional env fallback");
  });
}

async function scenario5WorkspaceAndTasks(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s5-", async (ws) => {
    const sharedDir = join(ws, "packages", "shared");
    const appDir = join(ws, "packages", "app");
    mkdirSync(sharedDir, { recursive: true });
    mkdirSync(appDir, { recursive: true });

    const binDir = dirname(ctx.binary);
    const binName = basename(ctx.binary);
    const binCmd = WINDOWS && binName.toLowerCase().endsWith(".exe")
      ? binName.slice(0, -4)
      : binName;

    writeTextFileSync(
      join(ws, "vael.jsonc"),
      JSON.stringify(
        {
          name: "@e2e/workspace",
          version: "0.1.0",
          workspaces: ["packages/*"],
          imports: {
            "@app/shared": "./packages/shared/index.ts",
          },
          tasks: {
            hello: `${quoteTaskToken(binCmd)} --allow-all ./packages/app/main.ts`,
          },
        },
        null,
        2,
      ),
    );
    writeTextFileSync(
      join(sharedDir, "vael.jsonc"),
      JSON.stringify({
        name: "@e2e/shared",
        version: "0.1.0",
        exports: { ".": "./index.ts" },
      }),
    );
    writeTextFileSync(
      join(sharedDir, "index.ts"),
      `export function greet(who: string): string {
  return "hello-" + who;
}
`,
    );
    writeTextFileSync(
      join(appDir, "vael.jsonc"),
      JSON.stringify({ name: "@e2e/app", version: "0.1.0" }),
    );
    writeTextFileSync(
      join(appDir, "main.ts"),
      `import { greet } from "@app/shared";
import { greet as greetPkg } from "@e2e/shared";
import { get } from "vael:os/env";

console.log(JSON.stringify({
  imp: greet("import-map"),
  pkg: greetPkg("workspace"),
  taskEnv: get("TASK_INHERITED_ENV") ?? null,
}));
`,
    );

    const appEntry = join(appDir, "main.ts");

    // Without --allow-fs=read / --allow-all: static named import must fail with Permission denied (NOT SyntaxError)
    const denied = await runCli(ctx.binary, [appEntry], { cwd: ws });
    assertNonZero(denied, "workspace import without read permission");
    assertIncludes(denied.stderr.toLowerCase(), "permission denied", "workspace import permission denied");
    assertNotIncludes(denied.stderr, "SyntaxError", "workspace import must not produce SyntaxError");

    // With scoped --allow-fs=read@tree:<ws> + --allow-env=read@key:TASK_INHERITED_ENV
    const scoped = await runCli(
      ctx.binary,
      [`--allow-fs=read@tree:${ws}`, "--allow-env=read@key:TASK_INHERITED_ENV", appEntry],
      { cwd: ws, env: { TASK_INHERITED_ENV: "yes" } },
    );
    assertExit(scoped, 0, "workspace import with scoped fs:read");
    const scopedJson = JSON.parse(scoped.stdout.trim()) as { imp: string; pkg: string; taskEnv: string | null };
    assertEq(scopedJson.imp, "hello-import-map", "imports map resolution");
    assertEq(scopedJson.pkg, "hello-workspace", "workspace package resolution");
    assertEq(scopedJson.taskEnv, "yes", "env read");

    // With --allow-all
    const allowAll = await runCli(ctx.binary, ["--allow-all", appEntry], { cwd: ws });
    assertExit(allowAll, 0, "workspace import with --allow-all");

    // Run task via `<bin> tasks hello` with inherited PATH + env
    const taskRes = await runCli(ctx.binary, ["tasks", "hello"], {
      cwd: ws,
      env: withPrependedPath(binDir, { TASK_INHERITED_ENV: "from-parent" }),
    });
    assertExit(taskRes, 0, "tasks hello");
    const taskJson = JSON.parse(taskRes.stdout.trim()) as { imp: string; pkg: string; taskEnv: string | null };
    assertEq(taskJson.imp, "hello-import-map", "task import map");
    assertEq(taskJson.pkg, "hello-workspace", "task workspace pkg");
    assertEq(taskJson.taskEnv, "from-parent", "task inherited env");
  });
}

async function scenario6TestRunner(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s6-", async (ws) => {
    const testsDir = join(ws, "tests");
    mkdirSync(testsDir, { recursive: true });

    writeTextFileSync(
      join(testsDir, "math.test.ts"),
      `import assert from "vael:assert";
import test from "vael:test";

test("adds numbers", () => {
  assert.strictEquals(2 + 3, 5);
});

test("multiplies numbers", () => {
  assert.strictEquals(3 * 4, 12);
});
`,
    );
    writeTextFileSync(
      join(testsDir, "strings.test.ts"),
      `import assert from "vael:assert";
import test from "vael:test";

test("concatenates strings", () => {
  assert.strictEquals("vael" + "js", "vaeljs");
});
`,
    );

    const passRes = await runCli(ctx.binary, ["--allow-all", "test", "tests/*.test.ts"], { cwd: ws });
    assertExit(passRes, 0, "test passing suite");
    assertIncludes(passRes.stdout, "3 passed, 0 failed", "test passing summary");

    const filterRes = await runCli(
      ctx.binary,
      ["--allow-all", "test", "--filter", "adds", "tests/math.test.ts"],
      { cwd: ws },
    );
    assertExit(filterRes, 0, "test --filter");
    assertIncludes(filterRes.stdout, "1 passed, 0 failed, 1 skipped", "test --filter summary");

    writeTextFileSync(
      join(testsDir, "failing.test.ts"),
      `import assert from "vael:assert";
import test from "vael:test";

test("intentional failure", () => {
  assert.strictEquals(1, 2);
});
`,
    );
    const failRes = await runCli(
      ctx.binary,
      ["--allow-all", "test", "tests/failing.test.ts"],
      { cwd: ws },
    );
    assertExit(failRes, 1, "test failing suite");

    const noMatchRes = await runCli(
      ctx.binary,
      ["--allow-all", "test", "tests/nonexistent-*.test.ts"],
      { cwd: ws },
    );
    assertNonZero(noMatchRes, "test non-matching glob");
  });
}

async function scenario7ImportAttributes(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s7-", async (ws) => {
    writeTextFileSync(join(ws, "data.json"), JSON.stringify({ engine: "vael", count: 7 }));
    writeTextFileSync(join(ws, "note.txt"), "hello-import-text");
    writeFileSync(join(ws, "blob.bin"), new Uint8Array([0, 1, 127, 255]));
    writeTextFileSync(
      join(ws, "entry.ts"),
      `import data from "./data.json" with { type: "json" };
import note from "./note.txt" with { type: "text" };
import blob from "./blob.bin" with { type: "bytes" };

console.log(JSON.stringify({
  json: data,
  text: note.trim(),
  isU8: blob instanceof Uint8Array,
  bytes: Array.from(blob),
}));
`,
    );

    const res = await runCli(ctx.binary, ["--allow-all", join(ws, "entry.ts")], { cwd: ws });
    assertExit(res, 0, "import attributes json/text/bytes");
    const out = JSON.parse(res.stdout.trim()) as {
      json: { engine: string; count: number };
      text: string;
      isU8: boolean;
      bytes: number[];
    };
    assertEq(out.json.engine, "vael", "json attribute");
    assertEq(out.json.count, 7, "json count");
    assertEq(out.text, "hello-import-text", "text attribute");
    assertEq(out.isU8, true, "bytes instanceof Uint8Array");
    assertEq(JSON.stringify(out.bytes), "[0,1,127,255]", "bytes content");
  });
}

async function scenario8VaelStdlibSmoke(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s8-", async (ws) => {
    const cfgJson = join(ws, "config.json");
    writeTextFileSync(cfgJson, JSON.stringify({ app: { name: "smoke", port: 8080 } }));

    const script = join(ws, "stdlib.ts");
    writeTextFileSync(
      script,
      `import assert from "vael:assert";
import { detectFormat, packBytesSync, unpackBytesSync } from "vael:archive";
import { buildConfigSync, jsonFile, map } from "vael:config";
import { createHash, randomBytes } from "vael:crypto";
import { exec } from "vael:exec";
import {
  isDirSync,
  isFileSync,
  mkdirSync,
  readTextFileSync,
  rmSync,
  writeTextFileSync,
} from "vael:fs";
import { createLogger, MemoryProvider } from "vael:log";
import { basename, join } from "vael:path";

// vael:fs + vael:path
const subDir = join(${JSON.stringify(ws)}, "sub");
mkdirSync(subDir, { recursive: true });
assert.strictEquals(isDirSync(subDir), true);
const filePath = join(subDir, "hello.txt");
writeTextFileSync(filePath, "vael-fs-ok");
assert.strictEquals(isFileSync(filePath), true);
assert.strictEquals(readTextFileSync(filePath), "vael-fs-ok");
assert.strictEquals(basename(filePath), "hello.txt");
rmSync(subDir, { recursive: true });
assert.strictEquals(isDirSync(subDir), false);

// vael:crypto
const digest = createHash("sha256").update("vaeljs").digest("hex");
assert.strictEquals(digest.length, 64);
const rnd = randomBytes(16);
assert.strictEquals(rnd.length, 16);

// vael:config
const cfg = buildConfigSync([
  jsonFile(${JSON.stringify(cfgJson)}),
  map({ app: { port: 9090 } }),
]);
assert.strictEquals(cfg.get("app.name"), "smoke");
assert.strictEquals(cfg.getNumber("app.port"), 9090);

// vael:log
const mem = new MemoryProvider();
const logger = createLogger({ name: "e2e", provider: mem });
logger.info("hello {who}", { who: "world" });
assert.strictEquals(mem.records.length, 1);

// vael:archive (tar.gz round-trip)
const packed = packBytesSync(
  [{ path: "pkg/item.txt", data: "archive-ok" }],
  { format: "tar.gz" },
);
assert.strictEquals(detectFormat(packed), "tar.gz");
const unpacked = unpackBytesSync(packed);
assert.strictEquals(unpacked.length, 1);
assert.strictEquals(unpacked[0].path, "pkg/item.txt");
assert.strictEquals(new TextDecoder().decode(unpacked[0].data), "archive-ok");

// vael:exec
const ver = await exec(${JSON.stringify(ctx.binary)}, ["--version"]);
assert.strictEquals(ver.code, 0);
assert.ok(ver.text().includes("0.0."));

console.log("vael-stdlib-ok");
`,
    );

    const res = await runCli(ctx.binary, ["--allow-all", script], { cwd: ws });
    assertExit(res, 0, "vael:* stdlib smoke");
    assertEq(res.stdout.trim(), "vael-stdlib-ok", "vael:* stdlib output");
  });
}

async function scenario9NodeCompatSmoke(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s9-", async (ws) => {
    const script = join(ws, "node_smoke.ts");
    writeTextFileSync(
      script,
      `import { Buffer } from "node:buffer";
import { createHash, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { basename, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { fileURLToPath, pathToFileURL } from "node:url";

// node:fs + node:path
const dir = join(${JSON.stringify(ws)}, "nodedir");
mkdirSync(dir, { recursive: true });
const f = join(dir, "n.txt");
writeFileSync(f, "node-fs-ok", "utf8");
if (!existsSync(f) || readFileSync(f, "utf8") !== "node-fs-ok") {
  throw new Error("node:fs failed");
}
if (basename(f) !== "n.txt") throw new Error("node:path failed");
rmSync(dir, { recursive: true, force: true });

// node:buffer + node:crypto + node:url
const b64 = Buffer.from("vaeljs", "utf8").toString("base64");
if (Buffer.from(b64, "base64").toString("utf8") !== "vaeljs") {
  throw new Error("node:buffer round-trip failed");
}
if (createHash("sha256").update("vaeljs").digest("hex").length !== 64) {
  throw new Error("node:crypto sha256 failed");
}
if (randomBytes(16).length !== 16) throw new Error("node:crypto randomBytes failed");
const u = pathToFileURL(f);
if (fileURLToPath(u) !== f) throw new Error("node:url round-trip failed");

// node:sqlite
const db = new DatabaseSync(":memory:");
db.exec("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL)");
db.prepare("INSERT INTO items (name) VALUES (?)").run("alpha");
const rows = db.prepare("SELECT name FROM items").all() as { name: string }[];
db.close();
if (rows.length !== 1 || rows[0].name !== "alpha") {
  throw new Error("node:sqlite query failed");
}

// node:http loopback 127.0.0.1:0
await new Promise<void>((resolvePromise, rejectPromise) => {
  const server = http.createServer((req, res) => {
    res.writeHead(200, { "content-type": "text/plain" });
    res.end("pong:" + (req.url ?? "/"));
  });
  server.on("error", rejectPromise);
  server.listen(0, "127.0.0.1", () => {
    const addr = server.address();
    if (!addr || typeof addr === "string") {
      server.close();
      rejectPromise(new Error("expected AddressInfo from server.address()"));
      return;
    }
    http.get(\`http://127.0.0.1:\${addr.port}/ping\`, (res) => {
      let body = "";
      res.on("data", (chunk: Uint8Array | string) => {
        body += typeof chunk === "string" ? chunk : Buffer.from(chunk).toString("utf8");
      });
      res.on("end", () => {
        server.close(() => {
          if (res.statusCode !== 200 || body !== "pong:/ping") {
            rejectPromise(new Error(\`unexpected http response: \${res.statusCode} \${body}\`));
            return;
          }
          resolvePromise();
        });
      });
    }).on("error", (err: Error) => {
      server.close(() => rejectPromise(err));
    });
  });
});

console.log("node-compat-ok");
`,
    );

    const res = await runCli(ctx.binary, ["--allow-all", script], { cwd: ws });
    assertExit(res, 0, "node:* compat smoke");
    assertEq(res.stdout.trim(), "node-compat-ok", "node:* compat output");
  });
}

async function scenario10TypesGeneration(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s10-", async (ws) => {
    const outDir = join(ws, "types");
    const res = await runCli(ctx.binary, ["types", "--out-dir", outDir], { cwd: ws });
    assertExit(res, 0, "types --out-dir");

    const requiredFiles = [
      join(outDir, "index.d.ts"),
      join(outDir, "globals.d.ts"),
      join(outDir, "vael", "fs.d.ts"),
      join(outDir, "node", "fs.d.ts"),
    ];
    for (const file of requiredFiles) {
      assert(isFileSync(file), `expected generated .d.ts file: ${file}`);
      assert(statSync(file).size > 0, `expected non-empty .d.ts file: ${file}`);
    }
  });
}

async function scenario11NonTtyRepl(ctx: EngineContext): Promise<void> {
  const res = await runCli(ctx.binary, [], {
    stdin: "null",
    timeoutMs: 10_000,
  });
  assertExit(res, 2, "non-TTY REPL exit code");
}

async function scenario12V8HttpAndDb(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-s12-", async (ws) => {
    const script = join(ws, "v8_http_db.ts");
    writeTextFileSync(
      script,
      `import { openSqlite } from "vael:db";
import { createRouter, json, serve } from "vael:http";

const router = createRouter();
router.get("/hello/{name}", (req) => json({ hello: req.param("name") }));

const server = serve({ host: "127.0.0.1", port: 0 }, router);
try {
  const res = await fetch(\`\${server.url}/hello/vael\`);
  if (res.status !== 200) throw new Error(\`unexpected status: \${res.status}\`);
  const payload = (await res.json()) as { hello: string };
  if (payload.hello !== "vael") throw new Error(\`unexpected json: \${JSON.stringify(payload)}\`);
} finally {
  await server.close();
}

await using db = await openSqlite(":memory:");
await db.execute("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)");
await db.insertInto("notes").values({ body: "v8-db-ok" }).execute();
const row = await db.sql<{ body: string }>\`SELECT body FROM notes WHERE id = \${1}\`.first();
if (!row || row.body !== "v8-db-ok") {
  throw new Error(\`unexpected vael:db row: \${JSON.stringify(row)}\`);
}

console.log("v8-http-db-ok");
`,
    );

    const res = await runCli(ctx.binary, ["--allow-all", script], { cwd: ws });
    assertExit(res, 0, "[vjs] vael:http + vael:db");
    assertEq(res.stdout.trim(), "v8-http-db-ok", "[vjs] vael:http + vael:db output");
  });
}

// ---------------------------------------------------------------------------
// Optional suites: --examples-dir and --live-net
// ---------------------------------------------------------------------------

async function runExamplesSuite(
  examplesDir: string,
  engines: EngineContext[],
  record: (label: string, fn: () => Promise<void>) => Promise<void>,
  recordSkip: (label: string, reason: string) => void,
): Promise<void> {
  if (!isDirSync(examplesDir)) {
    recordSkip("[examples] vaeljs-examples", `--examples-dir does not exist: ${examplesDir}`);
    return;
  }
  const resolved = resolve(examplesDir);
  const vjsCtx = engines.find((e) => e.engine === "vjs");
  const liteCtx = engines.find((e) => e.engine === "lite");

  if (vjsCtx) {
    await record("[examples/vjs] vjs --allow-all test tests/*.test.ts", async () => {
      const res = await runCli(
        vjsCtx.binary,
        ["--allow-all", "test", "tests/*.test.ts"],
        { cwd: resolved, timeoutMs: 120_000 },
      );
      assertExit(res, 0, "vaeljs-examples vjs test");
      assertIncludes(res.stdout, "0 failed", "vaeljs-examples vjs test summary");
    });

    await record("[examples/vjs] vjs tasks (list) & vjs tasks test", async () => {
      const listRes = await runCli(vjsCtx.binary, ["tasks"], { cwd: resolved });
      assertExit(listRes, 0, "vaeljs-examples vjs tasks");
      assertIncludes(listRes.stdout, "test", "vaeljs-examples task list");

      const runRes = await runCli(vjsCtx.binary, ["tasks", "test"], {
        cwd: resolved,
        env: withPrependedPath(dirname(vjsCtx.binary), { VAELJS_ALLOW_ALL: "1" }),
        timeoutMs: 120_000,
      });
      assertExit(runRes, 0, "vaeljs-examples vjs tasks test");
      assertIncludes(runRes.stdout, "0 failed", "vaeljs-examples vjs tasks test summary");
    });
  }

  if (liteCtx) {
    const liteFiles = [
      "tests/config.test.ts",
      "tests/crypto.test.ts",
      "tests/jwt.test.ts",
      "tests/validation.test.ts",
      "tests/cli.test.ts",
    ];
    await record("[examples/lite] vjs-lite --allow-all test (lite suite)", async () => {
      const res = await runCli(
        liteCtx.binary,
        ["--allow-all", "test", ...liteFiles],
        { cwd: resolved, timeoutMs: 120_000 },
      );
      assertExit(res, 0, "vaeljs-examples vjs-lite test");
      assertIncludes(res.stdout, "0 failed", "vaeljs-examples vjs-lite test summary");
    });

    await record("[examples/lite] vjs-lite tasks (list) & vjs-lite tasks test:lite", async () => {
      const listRes = await runCli(liteCtx.binary, ["tasks"], { cwd: resolved });
      assertExit(listRes, 0, "vaeljs-examples vjs-lite tasks");
      assertIncludes(listRes.stdout, "test:lite", "vaeljs-examples task list");

      const runRes = await runCli(liteCtx.binary, ["tasks", "test:lite"], {
        cwd: resolved,
        env: withPrependedPath(dirname(liteCtx.binary), { VAELJS_ALLOW_ALL: "1" }),
        timeoutMs: 120_000,
      });
      assertExit(runRes, 0, "vaeljs-examples vjs-lite tasks test:lite");
      assertIncludes(runRes.stdout, "0 failed", "vaeljs-examples vjs-lite tasks test:lite summary");
    });
  }
}

async function scenarioLiveNetNpm(ctx: EngineContext): Promise<void> {
  await withTempWorkspace("vaeljs-e2e-live-", async (ws) => {
    writeTextFileSync(
      join(ws, "vael.jsonc"),
      JSON.stringify({ name: "@e2e/live-net", version: "0.1.0" }, null, 2),
    );

    const addRes = await runCli(ctx.binary, ["add", "ms@2.1.3"], { cwd: ws, timeoutMs: 120_000 });
    assertExit(addRes, 0, "npm add ms@2.1.3");
    assert(isFileSync(join(ws, "vael.lock")), "expected vael.lock after add");

    const instRes = await runCli(ctx.binary, ["install"], { cwd: ws, timeoutMs: 120_000 });
    assertExit(instRes, 0, "npm install");

    const useRes = await runCli(
      ctx.binary,
      ["--allow-all", "-e", "import ms from 'ms'; console.log(ms('2s'));"],
      { cwd: ws },
    );
    assertExit(useRes, 0, "import installed npm package");
    assertEq(useRes.stdout.trim(), "2000", "ms('2s') output");

    const rmRes = await runCli(ctx.binary, ["remove", "ms"], { cwd: ws, timeoutMs: 120_000 });
    assertExit(rmRes, 0, "npm remove ms");
  });
}

// ---------------------------------------------------------------------------
// Entrypoint
// ---------------------------------------------------------------------------

/** Run the full user-acceptance E2E suite and return process exit code (`0` or `1`/`2`). */
export async function main(argv: readonly string[] = process.argv.slice(2)): Promise<number> {
  let opts: CliOptions;
  try {
    opts = parseArgs(argv);
  } catch (err) {
    console.error(`ERROR: ${err instanceof Error ? err.message : String(err)}`);
    console.error(USAGE);
    return 2;
  }

  if (opts.help) {
    console.log(USAGE);
    return 0;
  }

  const engines: EngineContext[] = [];
  if (opts.engine === "both" || opts.engine === "vjs") {
    const bin = resolveBinary(opts.vjsPath);
    if (!isFileSync(bin)) {
      console.error(`ERROR: vjs binary not found: ${opts.vjsPath} (resolved: ${bin})`);
      return 2;
    }
    engines.push({ engine: "vjs", label: "vjs", binary: bin });
  }
  if (opts.engine === "both" || opts.engine === "lite") {
    const bin = resolveBinary(opts.litePath);
    if (!isFileSync(bin)) {
      console.error(`ERROR: vjs-lite binary not found: ${opts.litePath} (resolved: ${bin})`);
      return 2;
    }
    engines.push({ engine: "lite", label: "vjs-lite", binary: bin });
  }

  console.log("TAP version 14");
  console.log(`# user-e2e engines=${engines.map((e) => `${e.label}(${e.binary})`).join(", ")}`);

  const outcomes: ScenarioOutcome[] = [];
  let nextId = 0;

  const record = async (label: string, fn: () => Promise<void>): Promise<void> => {
    nextId += 1;
    const id = nextId;
    const started = Date.now();
    try {
      await fn();
      const durationMs = Date.now() - started;
      outcomes.push({ id, label, status: "pass", durationMs });
      console.log(`ok ${id} - ${label} (${durationMs}ms)`);
    } catch (err) {
      const durationMs = Date.now() - started;
      const detail = err instanceof Error ? err.message : String(err);
      outcomes.push({ id, label, status: "fail", durationMs, detail });
      console.log(`not ok ${id} - ${label} (${durationMs}ms)`);
      for (const line of detail.split("\n")) {
        console.log(`  # ${line}`);
      }
    }
  };

  const recordSkip = (label: string, reason: string): void => {
    nextId += 1;
    const id = nextId;
    outcomes.push({ id, label, status: "skip", durationMs: 0, detail: reason });
    console.log(`ok ${id} - ${label} # SKIP ${reason}`);
  };

  for (const ctx of engines) {
    const tag = `[${ctx.label}]`;
    await record(`${tag} 1. Version & Help ergonomics`, () => scenario1VersionAndHelp(ctx));
    await record(`${tag} 2. Inline eval (-e) & TypeScript stripping`, () => scenario2EvalAndTypeScript(ctx));
    await record(`${tag} 3. Default-deny Vael.permissions UX`, () => scenario3Permissions(ctx));
    await record(`${tag} 4. Environment files (--env-file)`, () => scenario4EnvFiles(ctx));
    await record(`${tag} 5. Workspace vael.jsonc, imports & tasks`, () => scenario5WorkspaceAndTasks(ctx));
    await record(`${tag} 6. Test runner (vjs test)`, () => scenario6TestRunner(ctx));
    await record(`${tag} 7. Import attributes (json/text/bytes)`, () => scenario7ImportAttributes(ctx));
    await record(`${tag} 8. Core vael:* stdlib smoke`, () => scenario8VaelStdlibSmoke(ctx));
    await record(`${tag} 9. node:* compatibility smoke`, () => scenario9NodeCompatSmoke(ctx));
    await record(`${tag} 10. Types generation (types --out-dir)`, () => scenario10TypesGeneration(ctx));
    await record(`${tag} 11. Non-TTY REPL exit behavior`, () => scenario11NonTtyRepl(ctx));

    if (ctx.engine === "vjs") {
      await record(`${tag} 12. [vjs] vael:http loopback & vael:db SQLite`, () => scenario12V8HttpAndDb(ctx));
    }

    if (opts.liveNet) {
      await record(`${tag} [live-net] npm add / install / import / remove`, () => scenarioLiveNetNpm(ctx));
    }
  }

  if (opts.examplesDir !== undefined) {
    await runExamplesSuite(opts.examplesDir, engines, record, recordSkip);
  }

  const passed = outcomes.filter((o) => o.status === "pass").length;
  const failed = outcomes.filter((o) => o.status === "fail").length;
  const skipped = outcomes.filter((o) => o.status === "skip").length;

  console.log(`1..${outcomes.length}`);
  console.log(`# summary: total=${outcomes.length} passed=${passed} failed=${failed} skipped=${skipped}`);
  return failed === 0 ? 0 : 1;
}

try {
  process.exitCode = await main(process.argv.slice(2));
} catch (err) {
  console.error(`ERROR: ${err instanceof Error ? err.message : String(err)}`);
  process.exitCode = 1;
}
