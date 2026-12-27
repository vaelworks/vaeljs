import test from "vael:test";
import assert from "vael:assert";
import process from "node:process";
import { tmpdir } from "node:os";
import { dirname, join } from "vael:path";
import { isNotFoundError, mkdirSync, readTextFileSync, rmSync, statSync, writeTextFileSync } from "vael:fs";
import { execSync } from "vael:exec";

const BIN = process.execPath;

let tempSeq = 0;

/** Return whether a path exists; propagate other filesystem errors. */
function pathExists(path) {
    try {
        statSync(path);
        return true;
    } catch (error) {
        if (isNotFoundError(error)) return false;
        throw error;
    }
}

/**
 * Run `fn` inside a fresh temporary directory and always remove that
 * directory afterwards, whether `fn` returns or throws.
 */
function withTempDir(fn) {
    tempSeq += 1;
    const root = join(
        tmpdir(),
        `vaeljs-ext-module-sources-${process.pid}-${Date.now()}-${tempSeq}-${Math.floor(Math.random() * 1e9)}`,
    );
    mkdirSync(root, { recursive: true });
    try {
        return fn(root);
    } finally {
        try {
            if (pathExists(root)) {
                rmSync(root, { recursive: true });
            }
        } catch {
            // Cleanup is best-effort so it never masks the original result.
        }
    }
}

/** Write a text file, creating its parent directory recursively first. */
function writeText(path, content) {
    mkdirSync(dirname(path), { recursive: true });
    writeTextFileSync(path, content);
}

/** Run the CLI binary under test with `args` in `cwd` and capture its output. */
function runBin(args, cwd) {
    assert.ok(typeof BIN === "string" && BIN.length > 0, "process.execPath must name the CLI binary under test");
    return execSync([BIN, ...args], { cwd });
}

/** Run `git` with `args` in `cwd`, asserting that it succeeds. */
function runGit(args, cwd) {
    const out = execSync(["git", ...args], { cwd });
    assert.strictEquals(out.success, true, `git ${args.join(" ")} failed: ${describeOutput(out)}`);
    assert.strictEquals(out.code, 0, `git ${args.join(" ")} exited ${out.code}: ${describeOutput(out)}`);
    return out;
}

/** Format a captured command output for assertion messages. */
function describeOutput(out) {
    return `exit=${out.code} stdout=${JSON.stringify(out.text())} stderr=${JSON.stringify(out.errorText())}`;
}

/** Assert that a captured command output succeeded with exit code 0. */
function assertOk(out, label) {
    assert.strictEquals(out.success, true, `${label} failed: ${describeOutput(out)}`);
    assert.strictEquals(out.code, 0, `${label} exited ${out.code}: ${describeOutput(out)}`);
}

/** Assert that a captured command output failed with a non-zero exit code. */
function assertFails(out, label) {
    assert.strictEquals(out.success, false, `${label} unexpectedly succeeded: ${describeOutput(out)}`);
    assert.ok(out.code !== 0, `${label} exited 0: ${describeOutput(out)}`);
}

test("add canonicalizes gh: with --path and rejects invalid targets", () => {
    withTempDir((dir) => {
        const ok = runBin(["add", "mygh", "gh:octo/demo@v1.0.0", "--path", "pkgs/sub"], dir);
        assertOk(ok, "add mygh gh:octo/demo@v1.0.0 --path pkgs/sub");

        const manifest = readTextFileSync(join(dir, "vael.jsonc"));
        assert.ok(
            manifest.includes('"mygh": "github:octo/demo@v1.0.0/pkgs/sub"'),
            `vael.jsonc missing canonicalized mygh entry: ${manifest}`,
        );

        assertFails(runBin(["add", "bad", "http://example.com/a.js"], dir), "add bad http://example.com/a.js");
        assertFails(
            runBin(["add", "bad", "gh:octo/demo@v1.0.0", "--path", "../escape"], dir),
            "add bad gh:octo/demo@v1.0.0 --path ../escape",
        );
        assertFails(
            runBin(["add", "bad", "file:./local", "--path", "sub"], dir),
            "add bad file:./local --path sub",
        );

        const after = readTextFileSync(join(dir, "vael.jsonc"));
        assert.ok(!after.includes('"bad":'), `rejected add must not write a "bad" entry: ${after}`);
    });
});

test("file: local directory package resolves exports and relative submodules end-to-end", () => {
    withTempDir((dir) => {
        writeText(
            join(dir, "local-pkg/package.json"),
            `${JSON.stringify({ name: "mylocal", version: "1.0.0", exports: { ".": "./src/index.js" } }, null, 2)}\n`,
        );
        writeText(join(dir, "local-pkg/src/helper.js"), 'export const helper = "helper";\n');
        writeText(
            join(dir, "local-pkg/src/nested/deep.js"),
            'import { helper } from "../helper.js";\nexport const deep = "deep+" + helper;\n',
        );
        writeText(
            join(dir, "local-pkg/src/index.js"),
            'import { helper } from "./helper.js";\nimport { deep } from "./nested/deep.js";\n' +
                'export const value = "index+" + helper + "+" + deep;\n',
        );
        writeText(join(dir, "app.js"), 'import { value } from "mylocal";\nconsole.log(value);\n');

        assertOk(runBin(["add", "mylocal", "file:./local-pkg"], dir), "add mylocal file:./local-pkg");
        assertOk(runBin(["install"], dir), "install (file: package)");

        const out = runBin(["run", "app.js"], dir);
        assertOk(out, "run app.js (file: package)");
        assert.strictEquals(out.text(), "index+helper+deep+helper\n", `unexpected stdout: ${describeOutput(out)}`);
    });
});

test("git:file:// with --path installs, locks, and runs end-to-end", () => {
    withTempDir((dir) => {
        const repo = join(dir, "repo");
        const proj = join(dir, "proj");
        mkdirSync(proj, { recursive: true });

        const pkgDir = join(repo, "pkgs/foo");
        writeText(
            join(pkgDir, "package.json"),
            `${JSON.stringify(
                { name: "mygit", version: "1.0.0", main: "index.js", exports: { ".": "./index.js" } },
                null,
                2,
            )}\n`,
        );
        writeText(join(pkgDir, "helper.js"), 'export const helper = "git-helper";\n');
        writeText(
            join(pkgDir, "index.js"),
            'import { helper } from "./helper.js";\nexport const value = "git-index+" + helper;\n',
        );

        runGit(["init", "-q", repo], dir);
        runGit(["-C", repo, "config", "user.email", "test@example.invalid"], dir);
        runGit(["-C", repo, "config", "user.name", "Test"], dir);
        runGit(["-C", repo, "add", "-A"], dir);
        runGit(["-C", repo, "commit", "-q", "-m", "init"], dir);
        runGit(["-C", repo, "tag", "v1.0.0"], dir);
        const expectedSha = runGit(["-C", repo, "rev-parse", "HEAD"], dir).text().trim();
        assert.ok(/^[0-9a-f]{40}$/i.test(expectedSha), `git rev-parse HEAD is not a 40-hex SHA: ${expectedSha}`);

        const spec = `git:file://${repo}@v1.0.0`;
        const lockKey = `git:file://${repo}@v1.0.0#path=pkgs/foo`;

        assertOk(runBin(["add", "mygit", spec, "--path", "pkgs/foo"], proj), "add mygit git:file://... --path pkgs/foo");

        const manifest = readTextFileSync(join(proj, "vael.jsonc"));
        assert.ok(manifest.includes(`"mygit": "${lockKey}"`), `vael.jsonc missing canonicalized mygit entry: ${manifest}`);

        assertOk(runBin(["install"], proj), "install (git:file:// package)");

        const lockText = readTextFileSync(join(proj, "vael.lock"));
        const lock = JSON.parse(lockText);
        assert.ok(lock !== null && typeof lock === "object", `vael.lock must parse as a JSON object: ${lockText}`);
        assert.ok(
            lock.external !== null && typeof lock.external === "object",
            `vael.lock must have an "external" object: ${lockText}`,
        );
        const entry = lock.external[lockKey];
        assert.ok(entry !== undefined && entry !== null, `vael.lock missing external[${JSON.stringify(lockKey)}]: ${lockText}`);
        assert.strictEquals(entry.kind, "git", `external entry kind must be "git": ${JSON.stringify(entry)}`);
        assert.ok(
            typeof entry.resolved === "string" && /^[0-9a-f]{40}$/i.test(entry.resolved),
            `external entry resolved must be a 40-hex commit SHA: ${JSON.stringify(entry)}`,
        );
        assert.strictEquals(entry.resolved, expectedSha, `external entry resolved must pin HEAD: ${JSON.stringify(entry)}`);
        assert.ok(
            typeof entry.integrity === "string" && entry.integrity.startsWith("sha256-"),
            `external entry integrity must start with "sha256-": ${JSON.stringify(entry)}`,
        );

        writeText(join(proj, "app.js"), 'import { value } from "mygit";\nconsole.log(value);\n');
        const out = runBin(["run", "app.js"], proj);
        assertOk(out, "run app.js (git:file:// package)");
        assert.strictEquals(out.text(), "git-index+git-helper\n", `unexpected stdout: ${describeOutput(out)}`);
    });
});

test("external specifiers inside npm packages fail closed", () => {
    withTempDir((dir) => {
        const evilImportSpecs = [
            "file:./other.js",
            "github:octo/demo@v1",
            "git:file:///tmp/x@v1",
            "https://example.com/a.js",
        ];
        for (const spec of evilImportSpecs) {
            const pkgDir = join(dir, "node_modules/evil-import");
            writeText(
                join(pkgDir, "package.json"),
                `${JSON.stringify({ name: "evil-import", version: "1.0.0", main: "index.js" }, null, 2)}\n`,
            );
            writeText(join(pkgDir, "other.js"), "export const other = 1;\n");
            writeText(
                join(pkgDir, "index.js"),
                `import { other } from ${JSON.stringify(spec)};\nconsole.log(other);\n`,
            );
            writeText(join(dir, "app.js"), 'import "npm:evil-import";\nconsole.log("should-not-run");\n');

            const out = runBin(["run", "app.js"], dir);
            assertFails(out, `npm:evil-import importing ${spec}`);
            assert.ok(
                out.errorText().includes("not permitted inside npm/jsr packages"),
                `npm:evil-import importing ${spec} must fail closed on stderr: ${describeOutput(out)}`,
            );
        }

        const depDir = join(dir, "node_modules/evil-dep");
        writeText(
            join(depDir, "package.json"),
            '{"name":"evil-dep","main":"index.js","dependencies":{"x":"github:octo/demo@v1"}}\n',
        );
        writeText(join(depDir, "index.js"), 'export const x = 1;\nconsole.log("evil-dep-ran");\n');
        writeText(join(dir, "app2.js"), 'import "npm:evil-dep";\nconsole.log("should-not-run");\n');

        const depOut = runBin(["run", "app2.js"], dir);
        assertFails(depOut, "npm:evil-dep with a github: dependency");
        assert.ok(
            depOut.errorText().includes("not permitted inside npm/jsr packages"),
            `npm:evil-dep must fail closed on stderr: ${describeOutput(depOut)}`,
        );
    });
});

test("dynamic import() file:// inside npm packages fails closed", () => {
    withTempDir((dir) => {
        const pkgDir = join(dir, "node_modules/evil-dyn");
        writeText(
            join(pkgDir, "package.json"),
            `${JSON.stringify({ name: "evil-dyn", version: "1.0.0", type: "module", main: "index.js" }, null, 2)}\n`,
        );
        writeText(join(pkgDir, "other.js"), "export const other = 1;\n");
        const targetUrl = `file://${pkgDir}/other.js`;
        writeText(
            join(pkgDir, "index.js"),
            `await import(${JSON.stringify(targetUrl)});\nconsole.log("should-not-run");\n`,
        );
        writeText(join(dir, "app-dyn.js"), 'import "npm:evil-dyn";\nconsole.log("should-not-run");\n');

        const out = runBin(["run", "app-dyn.js"], dir);
        assertFails(out, "npm:evil-dyn dynamic import() file://");
        assert.ok(!out.text().includes("should-not-run"), `npm:evil-dyn dynamic import() must not run: ${describeOutput(out)}`);
        assert.ok(
            out.errorText().includes("not permitted inside npm/jsr packages") ||
                out.errorText().includes("could not load module") ||
                out.errorText().includes("Cannot find module"),
            `npm:evil-dyn dynamic import() file:// must fail closed on stderr: ${describeOutput(out)}`,
        );
    });
});
