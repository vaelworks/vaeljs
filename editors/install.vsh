#!/usr/bin/env vsh
// Install VaelJS editor integrations (VaelShell).
//
// Mirrors install.sh, install.ps1, and install.vts: same CLI, same safety
// guarantees, same 14-editor coverage. Never assumes the current working
// directory: sources are resolved relative to this script ($SCRIPT_DIR).

import std/fs
import std/paths

let allEditors = ["bat", "emacs", "fresh", "helix", "jetbrains", "nano", "neovim", "openidea", "ttt", "vi", "vim", "visual-studio", "vscode", "zed"]
let allEditorsString = "bat emacs fresh helix jetbrains nano neovim openidea ttt vi vim visual-studio vscode zed"
var srcDir = ""
let scriptDirVal = $SCRIPT_DIR
if (!is-undefined($scriptDirVal)) { $srcDir = $scriptDirVal }
if (is-empty($srcDir)) { $srcDir = "." }

let usageText = 'Usage: install.vsh [--editor <name[,name...]>] [<name>...] [options]

Install VaelJS editor integrations for one or more editors.

Editors (exact lowercase names):
  bat emacs fresh helix jetbrains nano neovim openidea ttt vi vim visual-studio vscode zed
  all            target all 14 editors

Options:
  --editor <name>   editor to install/uninstall; repeatable and
                    comma-separated (also --editor=<name>, and bare
                    positional <name> arguments are accepted)
  --list            list the supported editors and their resolved
                    target paths, then exit without modifying anything
  --dry-run         print every action without modifying anything
  --uninstall       remove installed files/dirs and managed config blocks
  --force           overwrite existing non-managed files/dirs if needed
                    (also passed to `code --install-extension`)
  --ref <git-ref>   git ref (branch/tag) to clone when piped remotely
                    (env VAELJS_REF, default dev)
  --repo <url>        git repository to clone (env VAELJS_REPO,
                    default https://github.com/vaelworks/vaeljs.git)
  --source-dir <dir>  use local editor sources from <dir> instead of
                    cloning (env VAELJS_SOURCE_DIR; <dir> may be an
                    editors/ directory or a repository root)
  --help, -h        show this help and exit

Examples:
  vsh ./editors/install.vsh -- --editor all
  vsh ./editors/install.vsh -- --editor nano,vi --editor helix
  vsh ./editors/install.vsh -- nano vim
  vsh ./editors/install.vsh -- --list
  vsh ./editors/install.vsh -- --dry-run --editor all
  vsh ./editors/install.vsh -- --uninstall --editor nano
  vsh ./editors/install.vsh -- --help
  curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.vsh | vsh - -- --editor all'

var refValue = ""
var repoValue = ""
var sourceDirValue = ""
var cloneDir = ""
var dryRun = false
var uninstallFlag = false
var forceFlag = false
var listOnly = false
var helpFlag = false
var selectedEditors = []
var homeDir = ""
var configDir = ""
var dataDir = ""
var isWindows = false
var isMacos = false

let hostOs = $host.OS
if ($hostOs == "windows") { $isWindows = true }
if ($hostOs == "darwin") { $isMacos = true }
let osEnvVal = $env.OS
if (!is-undefined($osEnvVal)) {
  if ($osEnvVal == "Windows_NT") { $isWindows = true }
}
if ($isWindows) { $isMacos = false }

fn resolvePaths() {
  var homeVal = ""
  var userProfileVal = ""
  var xdgConfigVal = ""
  var xdgDataVal = ""
  var appDataVal = ""
  var localAppDataVal = ""
  let homeEnv = $env.HOME
  if (!is-undefined($homeEnv)) { $homeVal = $homeEnv }
  let userProfileEnv = $env.USERPROFILE
  if (!is-undefined($userProfileEnv)) { $userProfileVal = $userProfileEnv }
  let xdgConfigEnv = $env.XDG_CONFIG_HOME
  if (!is-undefined($xdgConfigEnv)) { $xdgConfigVal = $xdgConfigEnv }
  let xdgDataEnv = $env.XDG_DATA_HOME
  if (!is-undefined($xdgDataEnv)) { $xdgDataVal = $xdgDataEnv }
  let appDataEnv = $env.APPDATA
  if (!is-undefined($appDataEnv)) { $appDataVal = $appDataEnv }
  let localAppDataEnv = $env.LOCALAPPDATA
  if (!is-undefined($localAppDataEnv)) { $localAppDataVal = $localAppDataEnv }

  if ($isWindows) {
    if (!is-empty($userProfileVal)) {
      $homeDir = $userProfileVal
    } else {
      $homeDir = $homeVal
    }
    if (!is-empty($xdgConfigVal)) {
      $configDir = $xdgConfigVal
    } else if (!is-empty($appDataVal)) {
      $configDir = $appDataVal
    } else {
      $configDir = join-path $homeDir "AppData" "Roaming"
    }
    if (!is-empty($xdgDataVal)) {
      $dataDir = $xdgDataVal
    } else if (!is-empty($localAppDataVal)) {
      $dataDir = $localAppDataVal
    } else {
      $dataDir = join-path $homeDir "AppData" "Local"
    }
  } else {
    if (!is-empty($homeVal)) {
      $homeDir = $homeVal
    } else {
      $homeDir = $userProfileVal
    }
    if (!is-empty($xdgConfigVal)) {
      $configDir = $xdgConfigVal
    } else {
      $configDir = join-path $homeDir ".config"
    }
    if (!is-empty($xdgDataVal)) {
      $dataDir = $xdgDataVal
    } else {
      $dataDir = join-path $homeDir ".local" "share"
    }
  }
  if (is-empty($homeDir)) {
    eprintln "error: cannot determine home directory (HOME/USERPROFILE unset)"
    exit(2)
  }
}

fn isEditorsDir(dir: string) bool {
  let marker = join-path $dir "nano" "vaeljs.nanorc"
  is-file($marker)
}

fn nearestEditorsDir(dir: string) string {
  if (isEditorsDir($dir)) { return $dir }
  let nested = join-path $dir "editors"
  if (isEditorsDir($nested)) { return $nested }
  ""
}

// Clone $repoValue at $refValue into a temp directory (removed after
// the install loop) and init only the submodules for the selected
// editors.
fn cloneRemoteSources() {
  if (!hasCmd("git")) {
    eprintln "error: git is required to install from a remote script (or pass --source-dir <dir>)"
    exit(1)
  }
  let tmpRoot = mktemp --dir
  $cloneDir = $tmpRoot
  let repoCloneDir = join-path $tmpRoot "repo"
  println "cloning $repoValue at $refValue ..."
  try {
    git clone --depth 1 --branch $refValue $repoValue $repoCloneDir
  } catch (err) {
    eprintln "error: failed to clone $repoValue at $refValue"
    exit(1)
  }
  for name in $selectedEditors {
    if ($name == "neovim" || $name == "zed" || $name == "fresh" || $name == "vscode" || $name == "visual-studio" || $name == "helix" || $name == "ttt") {
      let subPath = "editors/" + $name
      try {
        git -C $repoCloneDir submodule update --init --depth 1 $subPath
      } catch (err) {
        eprintln "error: failed to init submodule $subPath"
        exit(1)
      }
    }
  }
  $srcDir = join-path $repoCloneDir "editors"
  if (!isEditorsDir($srcDir)) {
    eprintln "error: cloned repository does not contain editors/nano/vaeljs.nanorc: $srcDir"
    exit(1)
  }
}

// Resolve $srcDir for an install run. --source-dir/VAELJS_SOURCE_DIR
// wins; otherwise a local checkout next to this script (or in the
// current directory, for piped runs) is used directly with zero
// network. When piped remotely with no local sources, clone remotely.
// --help/--list/--uninstall never clone: uninstall needs no sources.
fn resolveSourceDir() {
  if ($helpFlag || $listOnly || $uninstallFlag) { return }
  if (is-empty($refValue)) {
    let refEnv = $env.VAELJS_REF
    if (!is-undefined($refEnv)) { $refValue = $refEnv }
    if (is-empty($refValue)) { $refValue = "dev" }
  }
  if (is-empty($repoValue)) {
    let repoEnv = $env.VAELJS_REPO
    if (!is-undefined($repoEnv)) { $repoValue = $repoEnv }
    if (is-empty($repoValue)) { $repoValue = "https://github.com/vaelworks/vaeljs.git" }
  }
  if (is-empty($sourceDirValue)) {
    let sourceDirEnv = $env.VAELJS_SOURCE_DIR
    if (!is-undefined($sourceDirEnv)) { $sourceDirValue = $sourceDirEnv }
  }
  if (!is-empty($sourceDirValue)) {
    let foundDir = nearestEditorsDir($sourceDirValue)
    if (is-empty($foundDir)) {
      eprintln "error: --source-dir '$sourceDirValue' is not an editors directory (expected nano/vaeljs.nanorc under it or under it/editors)"
      exit(1)
    }
    $srcDir = $foundDir
    return
  }
  let localDir = nearestEditorsDir($srcDir)
  if (!is-empty($localDir)) {
    $srcDir = $localDir
    return
  }
  let cwdDir = nearestEditorsDir(".")
  if (!is-empty($cwdDir)) {
    $srcDir = $cwdDir
    return
  }
  cloneRemoteSources()
}

fn usageError(msg: string) {
  eprintln "error: $msg"
  eprintln $usageText
  exit(2)
}

// Refuse to clobber, with a clear message, unless --force was given.
fn clobberError(msg: string) {
  eprintln "error: $msg"
  eprintln "error: refusing to overwrite it; pass --force to overwrite"
  exit(1)
}

fn dryLog(msg: string) {
  println "[dry-run] $msg"
}

// --- String helpers --------------------------------------------------------

fn substr(s: string, start: long, count: long) string {
  var out = ""
  var i = 0
  while ($i < $count && $start + $i < length($s)) {
    let ch = $s[$start + $i]
    if (!is-undefined($ch)) { $out += $ch }
    $i = $i + 1
  }
  $out
}

fn startsWith(s: string, prefix: string) bool {
  if (length($s) < length($prefix)) { return false }
  var i = 0
  while ($i < length($prefix)) {
    if ($s[$i] != $prefix[$i]) { return false }
    $i = $i + 1
  }
  true
}

fn endsWith(s: string, suffix: string) bool {
  if (length($s) < length($suffix)) { return false }
  let tail = substr($s, length($s) - length($suffix), length($suffix))
  $tail == $suffix
}

fn stripWs(s: string) string {
  var out = ""
  var i = 0
  while ($i < length($s)) {
    let ch = $s[$i]
    if ($ch != " " && $ch != "\t" && $ch != "\r" && $ch != "\n") { $out += $ch }
    $i = $i + 1
  }
  $out
}

fn toLower(s: string) string {
  let upper = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
  let lower = "abcdefghijklmnopqrstuvwxyz"
  var out = ""
  var i = 0
  while ($i < length($s)) {
    let ch = $s[$i]
    let idx = $(index-of $upper $ch)
    if ($idx >= 0) {
      $out += $lower[$idx]
    } else {
      $out += $ch
    }
    $i = $i + 1
  }
  $out
}

fn isBlankLine(s: string) bool {
  var i = 0
  while ($i < length($s)) {
    let ch = $s[$i]
    if ($ch != " " && $ch != "\t" && $ch != "\r") { return false }
    $i = $i + 1
  }
  true
}

fn listContains(items: list[string], item: string) bool {
  let found = $(contains $items $item)
  $found
}

fn isSupportedEditor(name: string) bool {
  listContains($allEditors, $name)
}

fn addEditor(name: string) {
  if (!listContains($selectedEditors, $name)) {
    $selectedEditors += $name
  }
}

fn addEditorsCsv(csv: string) {
  let tokens = $(split $csv ",")
  for rawToken in $tokens {
    let token = toLower(stripWs($rawToken))
    if (is-empty($token)) {
      usageError "empty editor name in: $csv"
    }
    if ($token == "all") {
      for name in $allEditors {
        addEditor($name)
      }
    } else if (isSupportedEditor($token)) {
      addEditor($token)
    } else {
      usageError "unknown editor: $token (supported: $allEditorsString all)"
    }
  }
}

fn parentDir(p: string) string {
  if (is-empty($p)) { return "." }
  let par = pop-path $p
  if (is-empty($par)) { return "." }
  $par
}

fn ensureParentDir(file: string) {
  let dirPath = parentDir($file)
  if ($dryRun) {
    dryLog "mkdir -p $dirPath"
  } else {
    mkdir-all $dirPath
  }
}

// stat-file is lstat-like in vsh: a dangling symlink still reports
// is_file=true, but read-file on it throws. Detect that case, unlink
// the link itself (never its missing target), and report true.
fn removeDanglingLink(file: string) bool {
  let st = stat-file $file
  if (is-null($st)) { return false }
  if ($st.is_dir) { return false }
  var dangling = false
  try {
    let probeLines = read-file $file
    if (length($probeLines) < 0) { $dangling = true }
  } catch (err) {
    $dangling = true
  }
  if (!$dangling) { return false }
  try { rm-all $file } catch (err) { $dangling = $dangling }
  true
}

fn findLineIndex(lines: list[string], marker: string, startAt: long) long {
  var i = $startAt
  while ($i < length($lines)) {
    if ($lines[$i] == $marker) { return $i }
    $i = $i + 1
  }
  -1
}

fn readLines(file: string) list[string] {
  var lines = []
  var failed = false
  let st = stat-file $file
  if (!is-null($st) && !$st.is_dir) {
    try {
      let raw = read-file $file
      $lines = $raw
    } catch (err) {
      $failed = true
    }
  }
  if ($failed) { return [] }
  $lines
}

fn readBodyLines(bodyFile: string) list[string] {
  if (!is-file($bodyFile)) {
    eprintln "error: source not found: $bodyFile"
    exit(1)
  }
  var lines = []
  var failed = false
  try {
    let raw = read-file $bodyFile
    $lines = $raw
  } catch (err) {
    $failed = true
  }
  if ($failed) {
    eprintln "error: source not found: $bodyFile"
    exit(1)
  }
  $lines
}

// --- Target path helpers ---------------------------------------------------

fn batConfigDir() string {
  let batEnv = $env.BAT_CONFIG_DIR
  if (!is-undefined($batEnv) && !is-empty($batEnv)) { return $batEnv }
  let p = join-path $configDir "bat"
  $p
}

fn neovimTarget() string {
  if ($isWindows) {
    let p = join-path $dataDir "nvim-data" "site" "pack" "vaeljs" "start" "vaeljs.nvim"
    return $p
  }
  let p = join-path $dataDir "nvim" "site" "pack" "vaeljs" "start" "vaeljs.nvim"
  $p
}

fn vimTarget() string {
  if ($isWindows) {
    let p = join-path $homeDir "vimfiles" "pack" "vaeljs" "start" "vaeljs-vim"
    return $p
  }
  let p = join-path $homeDir ".vim" "pack" "vaeljs" "start" "vaeljs-vim"
  $p
}

fn visualStudioTarget() string {
  let p = join-path $homeDir ".vs" "Extensions" "vaeljs"
  $p
}

fn zedTarget() string {
  if ($isWindows) {
    let p = join-path $dataDir "Zed" "extensions" "dev" "vaeljs"
    return $p
  }
  let xdgDataEnv = $env.XDG_DATA_HOME
  if ($isMacos && is-empty($xdgDataEnv)) {
    let p = join-path $homeDir "Library" "Application Support" "Zed" "extensions" "dev" "vaeljs"
    return $p
  }
  let p = join-path $dataDir "zed" "extensions" "dev" "vaeljs"
  $p
}

fn editorTargetPath(name: string) string {
  if ($name == "bat") {
    let cfg = batConfigDir()
    let p = join-path $cfg "syntaxes" "VaelJS.sublime-syntax"
    return $p
  }
  if ($name == "emacs") {
    let p = join-path $configDir "emacs" "site-lisp" "vaeljs-mode.el"
    return $p
  }
  if ($name == "fresh") {
    let p = join-path $configDir "fresh" "packages" "vaeljs-fresh"
    return $p
  }
  if ($name == "helix") {
    let p = join-path $configDir "helix" "languages.toml"
    return $p
  }
  if ($name == "jetbrains") {
    let p = join-path $configDir "vaeljs-textmate-bundle"
    return $p
  }
  if ($name == "nano") {
    let nanorcPath = join-path $homeDir ".nanorc"
    let syntaxPath = join-path $homeDir ".nano" "vaeljs.nanorc"
    return $nanorcPath + " (syntax: " + $syntaxPath + ")"
  }
  if ($name == "neovim") {
    return neovimTarget()
  }
  if ($name == "openidea") {
    let p = join-path $configDir "openidea" "vaeljs"
    return $p
  }
  if ($name == "ttt") {
    let p = join-path $configDir "ttt" "plugins" "ttt-vaeljs"
    return $p
  }
  if ($name == "vi") {
    let p = join-path $homeDir ".exrc"
    return $p
  }
  if ($name == "vim") {
    return vimTarget()
  }
  if ($name == "visual-studio") {
    return visualStudioTarget()
  }
  if ($name == "vscode") {
    let vsDir = join-path $srcDir "vscode"
    return $vsDir + " (via: code --install-extension vaelworks.vaeljs)"
  }
  if ($name == "zed") {
    return zedTarget()
  }
  ""
}

fn printList() {
  for name in $allEditors {
    let tp = editorTargetPath($name)
    println "$name: $tp"
  }
}

// --- Filesystem helpers ----------------------------------------------------

// copyFile: a managed copy (inside a .vaeljs-managed dir) may overwrite
// freely; a standalone copy must be identical or --force must be set.
fn copyFile(src: string, dest: string, managed: bool) {
  if (!is-file($src)) {
    eprintln "error: source not found: $src"
    exit(1)
  }
  var srcReadable = true
  try {
    let srcProbe = read-file $src
    if (length($srcProbe) < 0) { $srcReadable = false }
  } catch (err) {
    $srcReadable = false
  }
  if (!$srcReadable) {
    eprintln "error: source not found: $src"
    exit(1)
  }
  if ($dryRun) {
    dryLog "copy $src -> $dest"
    return
  }
  // Unlink a dangling destination symlink itself instead of following
  // it (read-file/cp-all on it would crash or create its target).
  removeDanglingLink($dest)
  var destIsDir = false
  var destIsFile = false
  let destStat = stat-file $dest
  if (!is-null($destStat)) {
    if ($destStat.is_dir) { $destIsDir = true }
    if ($destStat.is_file) { $destIsFile = true }
  }
  if ($destIsDir) {
    if ($forceFlag) {
      rm-all $dest
    } else {
      clobberError "target is a directory: $dest"
    }
  } else if ($destIsFile && !$managed && !$forceFlag) {
    let srcLines = readLines($src)
    let destLines = readLines($dest)
    if ($srcLines == $destLines) {
      println "already up to date: $dest"
      return
    }
    clobberError "target exists with different content: $dest"
  }
  if ($destIsFile) { rm-all $dest }
  ensureParentDir($dest)
  cp-all $src $dest
  println "copy $src -> $dest"
}

// copyTree: recursive, never copies .git.
fn copyTree(src: string, dest: string) {
  if (!is-dir($src)) {
    eprintln "error: source directory not found: $src"
    exit(1)
  }
  if ($dryRun) {
    dryLog "copy directory $src -> $dest (excluding .git)"
    return
  }
  mkdir-all $dest
  copyTreeInto($src, $dest)
  println "copy directory $src -> $dest"
}

fn copyTreeInto(src: string, dest: string) {
  let entries = list-dir $src
  for entry in $entries {
    if ($entry.name == ".git") { continue }
    let srcPath = join-path $src $entry.name
    let destPath = join-path $dest $entry.name
    if ($entry.is_dir) {
      mkdir-all $destPath
      copyTreeInto($srcPath, $destPath)
    } else if ($entry.is_file) {
      ensureParentDir($destPath)
      if (is-file($destPath)) { rm-all $destPath }
      cp-all $srcPath $destPath
    }
  }
}

fn checkManagedDir(target: string) {
  if ($dryRun) { return }
  let st = stat-file $target
  if (is-null($st)) { return }
  if (!$st.is_dir) {
    if ($forceFlag) {
      rm-all $target
      return
    }
    clobberError "target exists and is not a directory: $target"
  }
  let marker = join-path $target ".vaeljs-managed"
  if (!is-file($marker) && !$forceFlag) {
    let entries = list-dir $target
    if (!is-empty($entries)) {
      clobberError "target directory exists and is not managed by vaeljs (no .vaeljs-managed marker): $target"
    }
  }
}

fn writeMarker(target: string) {
  let marker = join-path $target ".vaeljs-managed"
  if ($dryRun) {
    dryLog "write marker $marker"
    return
  }
  mkdir-all $target
  write-file $marker ["managed by vaeljs editor installers"]
}

fn removeFileTarget(target: string) {
  if ($dryRun) {
    dryLog "remove file $target"
    return
  }
  let st = stat-file $target
  if (is-null($st)) {
    println "not installed: $target"
    return
  }
  if ($st.is_file) {
    rm-all $target
    println "removed: $target"
  } else if ($st.is_dir) {
    eprintln "skip: $target is a directory (not removing)"
  } else {
    println "not installed: $target"
  }
}

fn removeManagedDir(editorName: string, target: string) {
  if ($dryRun) {
    dryLog "remove directory $target"
    return
  }
  let st = stat-file $target
  if (is-null($st)) {
    println "not installed: $target"
    return
  }
  if (!$st.is_dir) {
    if ($forceFlag) {
      rm-all $target
      println "removed: $target"
    } else {
      eprintln "skip: $editorName ($target is not a managed directory; pass --force to remove)"
    }
    return
  }
  if ($target == $homeDir || $target == "/" || is-empty($target)) {
    eprintln "error: refusing to remove unsafe path: $target"
    exit(1)
  }
  let marker = join-path $target ".vaeljs-managed"
  if (!is-file($marker) && !$forceFlag) {
    eprintln "skip: $editorName ($target has no .vaeljs-managed marker; pass --force to remove)"
    return
  }
  rm-all $target
  println "removed: $target"
}

// --- Managed config blocks -------------------------------------------------
// installManagedBlock replaces the block in place if the markers exist,
// otherwise appends it (with a blank-line separator). User lines outside
// the block are kept, so running this twice yields a byte-identical file
// with one block.

fn installManagedBlock(file: string, startMarker: string, endMarker: string, bodyLines: list[string], bodyLabel: string) {
  if ($dryRun) {
    dryLog "update managed block in $file (from $bodyLabel)"
    return
  }
  ensureParentDir($file)
  let lines = readLines($file)
  let startIndex = findLineIndex($lines, $startMarker, 0)
  var endAfterIndex = -1
  if ($startIndex >= 0) { $endAfterIndex = findLineIndex($lines, $endMarker, $startIndex + 1) }
  let endAnyIndex = findLineIndex($lines, $endMarker, 0)
  let validBlock = $startIndex >= 0 && $endAfterIndex > $startIndex
  var out = []
  if ($validBlock) {
    var inBlock = false
    var done = false
    for line in $lines {
      if ($line == $startMarker) {
        if (!$done) {
          $out += $startMarker
          for bodyLine in $bodyLines {
            $out += $bodyLine
          }
          $out += $endMarker
          $done = true
        }
        $inBlock = true
        continue
      }
      if ($inBlock) {
        if ($line == $endMarker) { $inBlock = false }
        continue
      }
      $out += $line
    }
  } else if ($startIndex < 0 && $endAnyIndex < 0) {
    for line in $lines {
      $out += $line
    }
    if (!is-empty($lines)) { $out += "" }
    $out += $startMarker
    for bodyLine in $bodyLines {
      $out += $bodyLine
    }
    $out += $endMarker
  } else {
    if (!$forceFlag) {
      clobberError "managed block markers in $file are incomplete (found only one of start/end markers)"
    }
    // --force: remove ONLY the orphaned/dangling marker line(s), never
    // user lines (an end-only marker loses just that line; a dangling
    // start marker loses just that line), then append a fresh block.
    var skipEndIndex = -1
    if ($endAnyIndex >= 0 && ($startIndex < 0 || $endAnyIndex < $startIndex)) { $skipEndIndex = $endAnyIndex }
    var idx = 0
    while ($idx < length($lines)) {
      if ($idx != $startIndex && $idx != $skipEndIndex) { $out += $lines[$idx] }
      $idx = $idx + 1
    }
    if (!is-empty($out)) { $out += "" }
    $out += $startMarker
    for bodyLine in $bodyLines {
      $out += $bodyLine
    }
    $out += $endMarker
  }
  removeDanglingLink($file)
  write-file $file $out
  println "update managed block in $file"
}

// removeManagedBlock removes the block (and the blank-line separator before
// it); user lines are preserved. Deletes the file if nothing but whitespace
// remains.
fn removeManagedBlock(file: string, startMarker: string, endMarker: string) {
  if ($dryRun) {
    dryLog "remove managed block from $file"
    return
  }
  if (removeDanglingLink($file)) {
    println "not installed: $file"
    return
  }
  if (!is-file($file)) {
    println "not installed: $file"
    return
  }
  let lines = readLines($file)
  let startIndex = findLineIndex($lines, $startMarker, 0)
  if ($startIndex < 0) {
    println "no managed block in $file"
    return
  }
  let endAfterIndex = findLineIndex($lines, $endMarker, $startIndex + 1)
  if ($endAfterIndex < 0) {
    if (!$forceFlag) {
      eprintln "error: managed block in $file has a start marker with no matching end marker after it; refusing to remove it; pass --force to remove only the dangling start marker"
      exit(1)
    }
    // --force: remove ONLY the dangling start-marker line; never delete
    // user lines after it (to EOF).
    var forcedOut = []
    var forcedIdx = 0
    while ($forcedIdx < length($lines)) {
      if ($forcedIdx != $startIndex) { $forcedOut += $lines[$forcedIdx] }
      $forcedIdx = $forcedIdx + 1
    }
    var forcedHasContent = false
    for forcedLine in $forcedOut {
      if (!isBlankLine($forcedLine)) { $forcedHasContent = true }
    }
    if ($forcedHasContent) {
      write-file $file $forcedOut
    } else {
      rm-all $file
    }
    println "remove managed block from $file"
    return
  }
  ensureParentDir($file)
  var out = []
  var inBlock = false
  var pendingBlank = false
  for line in $lines {
    if ($inBlock) {
      if ($line == $endMarker) { $inBlock = false }
      continue
    }
    if ($line == $startMarker) {
      $inBlock = true
      $pendingBlank = false
      continue
    }
    if ($pendingBlank) {
      $out += ""
      $pendingBlank = false
    }
    if ($line == "") {
      $pendingBlank = true
      continue
    }
    $out += $line
  }
  if ($pendingBlank) { $out += "" }

  var hasContent = false
  for outLine in $out {
    if (!isBlankLine($outLine)) { $hasContent = true }
  }
  if ($hasContent) {
    write-file $file $out
  } else {
    rm-all $file
  }
  println "remove managed block from $file"
}

// --- External commands -----------------------------------------------------

fn hasCmd(name: string) bool {
  let pathEnv = $env.PATH
  var pathStr = ""
  if (!is-undefined($pathEnv)) { $pathStr = $pathEnv }
  var sep = ":"
  if ($isWindows) { $sep = ";" }
  let dirs = $(split $pathStr $sep)
  var candidates = [$name]
  if ($isWindows) {
    // Honour PATHEXT, and always check at least .exe/.cmd/.bat shims.
    var extensions = [".exe", ".cmd", ".bat"]
    let pathextEnv = $env.PATHEXT
    if (!is-undefined($pathextEnv)) {
      let pathextDirs = $(split $pathextEnv ";")
      for pathextExt in $pathextDirs {
        let ext = toLower(stripWs($pathextExt))
        if (!is-empty($ext) && !listContains($extensions, $ext)) {
          $extensions += $ext
        }
      }
    }
    for extPath in $extensions {
      $candidates += $name + $extPath
    }
  }
  for dir in $dirs {
    var useDir = $dir
    if (is-empty($useDir)) { $useDir = "." }
    for cand in $candidates {
      let candidatePath = join-path $useDir $cand
      if (is-file($candidatePath)) { return true }
    }
  }
  false
}

fn rebuildBatCache() {
  let cfgDir = batConfigDir()
  if ($dryRun) {
    dryLog "BAT_CONFIG_DIR=$cfgDir bat cache --build"
    return
  }
  if (hasCmd("bat")) {
    let prevBat = $env.BAT_CONFIG_DIR
    export BAT_CONFIG_DIR = $cfgDir
    try { bat cache --build }
    if (is-undefined($prevBat)) {
      unset BAT_CONFIG_DIR
    } else {
      export BAT_CONFIG_DIR = $prevBat
    }
    println "bat cache --build (BAT_CONFIG_DIR=$cfgDir)"
  }
}

// --- Per-editor install/uninstall ------------------------------------------

fn installBat() {
  let src = join-path $srcDir "bat" "VaelJS.sublime-syntax"
  let cfg = batConfigDir()
  let dest = join-path $cfg "syntaxes" "VaelJS.sublime-syntax"
  copyFile($src, $dest, false)
  rebuildBatCache()
}

fn uninstallBat() {
  let cfg = batConfigDir()
  let dest = join-path $cfg "syntaxes" "VaelJS.sublime-syntax"
  removeFileTarget($dest)
  rebuildBatCache()
}

fn installEmacs() {
  let src = join-path $srcDir "emacs" "vaeljs-mode.el"
  let dest = join-path $configDir "emacs" "site-lisp" "vaeljs-mode.el"
  copyFile($src, $dest, false)
}

fn uninstallEmacs() {
  let dest = join-path $configDir "emacs" "site-lisp" "vaeljs-mode.el"
  removeFileTarget($dest)
}

fn installFresh() {
  let target = join-path $configDir "fresh" "packages" "vaeljs-fresh"
  checkManagedDir($target)
  let srcPkg = join-path $srcDir "fresh" "package.json"
  let destPkg = join-path $target "package.json"
  copyFile($srcPkg, $destPkg, true)
  let srcGrammars = join-path $srcDir "fresh" "grammars"
  let destGrammars = join-path $target "grammars"
  copyTree($srcGrammars, $destGrammars)
  writeMarker($target)
}

fn uninstallFresh() {
  let target = join-path $configDir "fresh" "packages" "vaeljs-fresh"
  removeManagedDir("fresh", $target)
}

fn installHelix() {
  let file = join-path $configDir "helix" "languages.toml"
  let bodyFile = join-path $srcDir "helix" "languages.toml"
  let bodyLines = readBodyLines($bodyFile)
  installManagedBlock($file, "# >>> vaeljs >>>", "# <<< vaeljs <<<", $bodyLines, $bodyFile)
}

fn uninstallHelix() {
  let file = join-path $configDir "helix" "languages.toml"
  removeManagedBlock($file, "# >>> vaeljs >>>", "# <<< vaeljs <<<")
}

fn installJetbrains() {
  let target = join-path $configDir "vaeljs-textmate-bundle"
  checkManagedDir($target)
  let srcPkg = join-path $srcDir "jetbrains" "package.json"
  let destPkg = join-path $target "package.json"
  copyFile($srcPkg, $destPkg, true)
  let srcSyntax = join-path $srcDir "jetbrains" "syntaxes" "vaeljs.tmLanguage.json"
  let destSyntax = join-path $target "syntaxes" "vaeljs.tmLanguage.json"
  copyFile($srcSyntax, $destSyntax, true)
  writeMarker($target)
}

fn uninstallJetbrains() {
  let target = join-path $configDir "vaeljs-textmate-bundle"
  removeManagedDir("jetbrains", $target)
}

fn installNano() {
  let src = join-path $srcDir "nano" "vaeljs.nanorc"
  let dest = join-path $homeDir ".nano" "vaeljs.nanorc"
  copyFile($src, $dest, false)
  let file = join-path $homeDir ".nanorc"
  let bodyFile = join-path $srcDir "nano" "vaeljs.nanorc"
  installManagedBlock($file, "# >>> vaeljs >>>", "# <<< vaeljs <<<", ['include "~/.nano/vaeljs.nanorc"'], "nano include")
}

fn uninstallNano() {
  let dest = join-path $homeDir ".nano" "vaeljs.nanorc"
  removeFileTarget($dest)
  let file = join-path $homeDir ".nanorc"
  removeManagedBlock($file, "# >>> vaeljs >>>", "# <<< vaeljs <<<")
}

fn installNeovim() {
  let target = neovimTarget()
  checkManagedDir($target)
  let subs = ["after", "ftdetect", "lua", "plugin", "syntax"]
  for sub in $subs {
    let subSrc = join-path $srcDir "neovim" $sub
    if (is-dir($subSrc)) {
      let subDest = join-path $target $sub
      copyTree($subSrc, $subDest)
    }
  }
  writeMarker($target)
}

fn uninstallNeovim() {
  let target = neovimTarget()
  removeManagedDir("neovim", $target)
}

fn installOpenidea() {
  let target = join-path $configDir "openidea" "vaeljs"
  checkManagedDir($target)
  let srcToml = join-path $srcDir "openidea" "vaeljs.toml"
  let destToml = join-path $target "vaeljs.toml"
  copyFile($srcToml, $destToml, true)
  let srcJsToml = join-path $srcDir "openidea" "vaeljs-js.toml"
  let destJsToml = join-path $target "vaeljs-js.toml"
  copyFile($srcJsToml, $destJsToml, true)
  let srcSyntax = join-path $srcDir "openidea" "syntaxes" "vaeljs.tmLanguage.json"
  let destSyntax = join-path $target "syntaxes" "vaeljs.tmLanguage.json"
  copyFile($srcSyntax, $destSyntax, true)
  writeMarker($target)
}

fn uninstallOpenidea() {
  let target = join-path $configDir "openidea" "vaeljs"
  removeManagedDir("openidea", $target)
}

fn installTtt() {
  let target = join-path $configDir "ttt" "plugins" "ttt-vaeljs"
  checkManagedDir($target)
  let srcManifest = join-path $srcDir "ttt" "plugin.ttt.json"
  let destManifest = join-path $target "plugin.ttt.json"
  copyFile($srcManifest, $destManifest, true)
  let srcInit = join-path $srcDir "ttt" "init.lua"
  let destInit = join-path $target "init.lua"
  copyFile($srcInit, $destInit, true)
  let srcPluginGrammar = join-path $srcDir "ttt" "vaeljs.tmLanguage.json"
  let destPluginGrammar = join-path $target "vaeljs.tmLanguage.json"
  copyFile($srcPluginGrammar, $destPluginGrammar, true)
  writeMarker($target)
  # Keep the grammar available even before the plugin is approved: the
  # plugin copies the identical file here itself on approval.
  let src = join-path $srcDir "ttt" "vaeljs.tmLanguage.json"
  let dest = join-path $configDir "ttt" "grammars" "vaeljs.tmLanguage.json"
  copyFile($src, $dest, false)
}

fn uninstallTtt() {
  let target = join-path $configDir "ttt" "plugins" "ttt-vaeljs"
  removeManagedDir("ttt", $target)
  let dest = join-path $configDir "ttt" "grammars" "vaeljs.tmLanguage.json"
  removeFileTarget($dest)
}

fn installVi() {
  let file = join-path $homeDir ".exrc"
  let bodyFile = join-path $srcDir "vi" "vaeljs.exrc"
  let bodyLines = readBodyLines($bodyFile)
  installManagedBlock($file, '" # >>> vaeljs >>>', '" # <<< vaeljs <<<', $bodyLines, $bodyFile)
}

fn uninstallVi() {
  let file = join-path $homeDir ".exrc"
  removeManagedBlock($file, '" # >>> vaeljs >>>', '" # <<< vaeljs <<<')
}

fn installVim() {
  let target = vimTarget()
  checkManagedDir($target)
  let srcFtdetect = join-path $srcDir "vim" "ftdetect" "vaeljs.vim"
  let destFtdetect = join-path $target "ftdetect" "vaeljs.vim"
  copyFile($srcFtdetect, $destFtdetect, true)
  let srcSyntax = join-path $srcDir "vim" "syntax" "vaeljs.vim"
  let destSyntax = join-path $target "syntax" "vaeljs.vim"
  copyFile($srcSyntax, $destSyntax, true)
  writeMarker($target)
}

fn uninstallVim() {
  let target = vimTarget()
  removeManagedDir("vim", $target)
}

fn installVisualStudio() {
  if (!$isWindows) {
    println "skip: visual-studio (Windows only)"
    return
  }
  let target = visualStudioTarget()
  checkManagedDir($target)
  let srcGrammar = join-path $srcDir "visual-studio" "Grammars" "vaeljs.tmLanguage.json"
  let destGrammar = join-path $target "Grammars" "vaeljs.tmLanguage.json"
  copyFile($srcGrammar, $destGrammar, true)
  let srcCfg = join-path $srcDir "visual-studio" "Grammars" "language-configuration.json"
  let destCfg = join-path $target "Grammars" "language-configuration.json"
  copyFile($srcCfg, $destCfg, true)
  writeMarker($target)
}

fn uninstallVisualStudio() {
  if (!$isWindows) {
    println "skip: visual-studio (Windows only)"
    return
  }
  let target = visualStudioTarget()
  removeManagedDir("visual-studio", $target)
}

fn installVscode() {
  let vscodeDir = join-path $srcDir "vscode"
  let pkgFile = join-path $vscodeDir "package.json"
  if (!hasCmd("pnpm") || !hasCmd("code") || !is-file($pkgFile)) {
    println "skip: vscode (requires pnpm and code on PATH)"
    return
  }
  if ($dryRun) {
    dryLog "cd $vscodeDir && pnpm install && pnpm package"
    if ($forceFlag) {
      dryLog "code --install-extension <vsix> --force"
    } else {
      dryLog "code --install-extension <vsix>"
    }
    return
  }
  let origDir = pwd()
  cd $vscodeDir
  try {
    pnpm install
  } catch (err) {
    cd $origDir
    eprintln "error: pnpm install failed: $err.message"
    exit(1)
  }
  try {
    pnpm package
  } catch (err) {
    cd $origDir
    eprintln "error: pnpm package failed: $err.message"
    exit(1)
  }
  cd $origDir
  var vsix = ""
  var vsixCount = 0
  var bestMtime = -1
  var hasMtime = false
  let entries = list-dir $vscodeDir
  for entry in $entries {
    if (endsWith($entry.name, ".vsix")) {
      $vsixCount = $vsixCount + 1
      var candMtime = -1
      var candHasMtime = false
      let candStat = stat-file $entry.path
      if (!is-null($candStat)) {
        try {
          let mtimeVal = $candStat.mtime
          if (!is-undefined($mtimeVal) && !is-null($mtimeVal)) {
            $candMtime = $mtimeVal
            $candHasMtime = true
          }
        } catch (err) { $candHasMtime = $candHasMtime }
        if (!$candHasMtime) {
          try {
            let modifiedVal = $candStat.modified
            if (!is-undefined($modifiedVal) && !is-null($modifiedVal)) {
              $candMtime = $modifiedVal
              $candHasMtime = true
            }
          } catch (err) { $candHasMtime = $candHasMtime }
        }
      }
      if ($candHasMtime) {
        if (!$hasMtime || $candMtime > $bestMtime) {
          $bestMtime = $candMtime
          $vsix = $entry.path
        }
        $hasMtime = true
      } else if (!$hasMtime) {
        $vsix = $entry.path
      }
    }
  }
  if ($vsixCount > 1 && !$hasMtime) {
    eprintln "warning: multiple .vsix files in $vscodeDir and stat-file exposes no mtime/modified; picking $vsix"
  }
  if (is-empty($vsix)) {
    eprintln "error: vscode package produced no .vsix in $vscodeDir"
    exit(1)
  }
  if ($forceFlag) {
    try {
      code --install-extension $vsix --force
    } catch (err) {
      eprintln "error: code --install-extension failed: $err.message"
      exit(1)
    }
  } else {
    try {
      code --install-extension $vsix
    } catch (err) {
      eprintln "error: code --install-extension failed: $err.message"
      exit(1)
    }
  }
  println "copy $vscodeDir -> vscode extension vaelworks.vaeljs ($vsix)"
}

fn uninstallVscode() {
  if (!hasCmd("code")) {
    println "skip: vscode (requires code on PATH)"
    return
  }
  if ($dryRun) {
    dryLog "code --uninstall-extension vaelworks.vaeljs"
    return
  }
  try { code --uninstall-extension vaelworks.vaeljs }
  println "removed: vscode extension vaelworks.vaeljs"
}

fn installZed() {
  let target = zedTarget()
  checkManagedDir($target)
  let srcToml = join-path $srcDir "zed" "extension.toml"
  let destToml = join-path $target "extension.toml"
  copyFile($srcToml, $destToml, true)
  let srcLangs = join-path $srcDir "zed" "languages"
  let destLangs = join-path $target "languages"
  copyTree($srcLangs, $destLangs)
  writeMarker($target)
}

fn uninstallZed() {
  let target = zedTarget()
  removeManagedDir("zed", $target)
}

fn installEditor(name: string) {
  if ($name == "bat") { installBat() } else if ($name == "emacs") { installEmacs() } else if ($name == "fresh") { installFresh() } else if ($name == "helix") { installHelix() } else if ($name == "jetbrains") { installJetbrains() } else if ($name == "nano") { installNano() } else if ($name == "neovim") { installNeovim() } else if ($name == "openidea") { installOpenidea() } else if ($name == "ttt") { installTtt() } else if ($name == "vi") { installVi() } else if ($name == "vim") { installVim() } else if ($name == "visual-studio") { installVisualStudio() } else if ($name == "vscode") { installVscode() } else if ($name == "zed") { installZed() } else { usageError "unknown editor: $name" }
}

fn uninstallEditor(name: string) {
  if ($name == "bat") { uninstallBat() } else if ($name == "emacs") { uninstallEmacs() } else if ($name == "fresh") { uninstallFresh() } else if ($name == "helix") { uninstallHelix() } else if ($name == "jetbrains") { uninstallJetbrains() } else if ($name == "nano") { uninstallNano() } else if ($name == "neovim") { uninstallNeovim() } else if ($name == "openidea") { uninstallOpenidea() } else if ($name == "ttt") { uninstallTtt() } else if ($name == "vi") { uninstallVi() } else if ($name == "vim") { uninstallVim() } else if ($name == "visual-studio") { uninstallVisualStudio() } else if ($name == "vscode") { uninstallVscode() } else if ($name == "zed") { uninstallZed() } else { usageError "unknown editor: $name" }
}

// --- Argument parsing ------------------------------------------------------

var argIndex = 0
let argList = $args
while ($argIndex < length($argList)) {
  let arg = $argList[$argIndex]
  if ($arg == "--help" || $arg == "-h") {
    $helpFlag = true
  } else if ($arg == "--list") {
    $listOnly = true
  } else if ($arg == "--dry-run") {
    $dryRun = true
  } else if ($arg == "--uninstall") {
    $uninstallFlag = true
  } else if ($arg == "--force") {
    $forceFlag = true
  } else if ($arg == "--ref") {
    if ($argIndex + 1 >= length($argList)) {
      usageError "--ref requires a value"
    }
    let refArgVal = $argList[$argIndex + 1]
    $refValue = $refArgVal
    $argIndex = $argIndex + 1
  } else if (startsWith($arg, "--ref=")) {
    let refArgVal = substr($arg, 6, length($arg) - 6)
    if (is-empty($refArgVal)) { usageError "--ref requires a value" }
    $refValue = $refArgVal
  } else if ($arg == "--repo") {
    if ($argIndex + 1 >= length($argList)) {
      usageError "--repo requires a value"
    }
    let repoArgVal = $argList[$argIndex + 1]
    $repoValue = $repoArgVal
    $argIndex = $argIndex + 1
  } else if (startsWith($arg, "--repo=")) {
    let repoArgVal = substr($arg, 7, length($arg) - 7)
    if (is-empty($repoArgVal)) { usageError "--repo requires a value" }
    $repoValue = $repoArgVal
  } else if ($arg == "--source-dir") {
    if ($argIndex + 1 >= length($argList)) {
      usageError "--source-dir requires a value"
    }
    let sourceDirArgVal = $argList[$argIndex + 1]
    $sourceDirValue = $sourceDirArgVal
    $argIndex = $argIndex + 1
  } else if (startsWith($arg, "--source-dir=")) {
    let sourceDirArgVal = substr($arg, 13, length($arg) - 13)
    if (is-empty($sourceDirArgVal)) { usageError "--source-dir requires a value" }
    $sourceDirValue = $sourceDirArgVal
  } else if ($arg == "--editor") {
    if ($argIndex + 1 >= length($argList)) {
      usageError "--editor requires a value"
    }
    let editorValue = $argList[$argIndex + 1]
    addEditorsCsv($editorValue)
    $argIndex = $argIndex + 1
  } else if (startsWith($arg, "--editor=")) {
    let editorValue = substr($arg, 9, length($arg) - 9)
    if (is-empty($editorValue)) {
      usageError "--editor requires a value"
    }
    addEditorsCsv($editorValue)
  } else if ($arg == "--") {
    // Transparent separator: vsh itself consumes the -- in
    // `vsh ./install.vsh -- --dry-run`, but if one reaches $args it
    // must not turn following flags into editor names.
    let separator = $arg
    if (length($separator) < 0) { $helpFlag = true }
  } else if (startsWith($arg, "-")) {
    usageError "unknown flag: $arg"
  } else {
    addEditorsCsv($arg)
  }
  $argIndex = $argIndex + 1
}

if ($helpFlag) {
  println $usageText
  exit(0)
}

resolvePaths()

if ($listOnly) {
  printList()
  exit(0)
}

if (is-empty($selectedEditors)) {
  usageError "no editor specified (use --editor <name>, a positional <name>, or --editor all)"
}

resolveSourceDir()

for editorName in $selectedEditors {
  if ($uninstallFlag) {
    uninstallEditor($editorName)
  } else {
    installEditor($editorName)
  }
}

if (!is-empty($cloneDir)) {
  rm-all $cloneDir
}
