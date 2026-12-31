# Install VaelJS editor integrations (PowerShell — Windows PowerShell 5.1
# and cross-platform pwsh 7+ on Windows/Linux/macOS).
#
# Mirrors install.sh, install.vts, and install.vsh: same CLI, same safety
# guarantees, same 14-editor coverage. Never assumes the current working
# directory: sources are resolved relative to this script ($PSScriptRoot).
[CmdletBinding(PositionalBinding = $false)]
param(
    [string[]]$Editor = @(),
    [string]$Ref = '',
    [string]$Repo = '',
    [string]$SourceDir = '',
    [switch]$List,
    [switch]$DryRun,
    [switch]$Uninstall,
    [switch]$Force,
    [switch]$Help,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$RemainingArgs = @()
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# $PSScriptRoot (and $MyInvocation.MyCommand.Path) are empty when the
# script is piped via stdin, e.g. `irm <url> | iex`; fall back to the
# current directory then (local-checkout detection and remote-clone
# source resolution below handle the stdin case).
$ScriptDir = ''
try {
    if (-not [string]::IsNullOrEmpty($PSScriptRoot)) {
        $ScriptDir = $PSScriptRoot
    } elseif (($null -ne $MyInvocation) -and ($null -ne $MyInvocation.MyCommand) -and (-not [string]::IsNullOrEmpty($MyInvocation.MyCommand.Path))) {
        $ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    }
} catch {
    $ScriptDir = ''
}
if ([string]::IsNullOrEmpty($ScriptDir)) {
    $ScriptDir = (Get-Location).Path
}
$Script:SrcDir = $ScriptDir
$Script:RefValue = $Ref
$Script:RepoValue = $Repo
$Script:SourceDirValue = $SourceDir
$Script:CloneDir = ''

$AllEditors = @(
    'bat', 'emacs', 'fresh', 'helix', 'jetbrains', 'nano', 'neovim',
    'openidea', 'ttt', 'vi', 'vim', 'visual-studio', 'vscode', 'zed'
)

$Script:EditorsSelected = New-Object System.Collections.ArrayList
$Script:DryRun = [bool]$DryRun
$Script:Uninstall = [bool]$Uninstall
$Script:Force = [bool]$Force
$Script:ListOnly = [bool]$List
$Script:HelpRequested = $false

$HomeDir = ''
$ConfigDir = ''
$DataDir = ''

function Write-Log {
    param([string]$Message)
    [Console]::Out.WriteLine($Message)
}

function Write-DryLog {
    param([string]$Message)
    [Console]::Out.WriteLine("[dry-run] $Message")
}

function Write-ErrorLine {
    param([string]$Message)
    [Console]::Error.WriteLine($Message)
}

function Print-Usage {
    param([bool]$ToError = $false)
    $text = @'
Usage: install.ps1 [-Editor <name[,name...]>] [<name>...] [options]

Install VaelJS editor integrations for one or more editors.

Editors (exact lowercase names):
  bat emacs fresh helix jetbrains nano neovim openidea ttt vi vim visual-studio vscode zed
  all            target all 14 editors

Options:
  -Editor <name>    editor to install/uninstall; repeatable and
                    comma-separated (also --editor <name>,
                    --editor=<name>, and bare positional <name>
                    arguments are accepted)
  -List (also --list)
                    list the supported editors and their resolved
                    target paths, then exit without modifying anything
  -DryRun (also --dry-run)
                    print every action without modifying anything
  -Uninstall (also --uninstall)
                    remove installed files/dirs and managed config blocks
  -Force (also --force)
                    overwrite existing non-managed files/dirs if needed
                    (also passed to `code --install-extension`)
  -Ref <git-ref> (also --ref <git-ref>)
                    git ref (branch/tag) to clone when piped remotely
                    (env VAELJS_REF, default dev)
  -Repo <url> (also --repo <url>)
                    git repository to clone (env VAELJS_REPO,
                    default https://github.com/vaelworks/vaeljs.git)
  -SourceDir <dir> (also --source-dir <dir>)
                    use local editor sources from <dir> instead of
                    cloning (env VAELJS_SOURCE_DIR; <dir> may be an
                    editors/ directory or a repository root)
  -Help, --help, -h show this help and exit

Examples:
  ./editors/install.ps1 -Editor all
  pwsh ./editors/install.ps1 -Editor all
  pwsh ./editors/install.ps1 --editor nano,vi --editor helix
  pwsh ./editors/install.ps1 nano vim
  pwsh ./editors/install.ps1 -List
  pwsh ./editors/install.ps1 -DryRun -Editor all
  pwsh ./editors/install.ps1 -Uninstall -Editor nano
  & ([scriptblock]::Create((irm https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.ps1))) -Editor all
'@
    if ($ToError) {
        [Console]::Error.WriteLine($text)
    } else {
        [Console]::Out.WriteLine($text)
    }
}

function Exit-UsageError {
    param([string]$Message)
    Write-ErrorLine "error: $Message"
    Print-Usage -ToError $true
    exit 2
}

function Exit-ClobberError {
    param([string]$Message)
    Write-ErrorLine "error: $Message"
    Write-ErrorLine 'error: refusing to overwrite it; pass --force to overwrite'
    exit 1
}

# --- Platform / path resolution -------------------------------------------

function Test-IsWindowsPlatform {
    return ([Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT)
}

function Test-IsMacOSPlatform {
    try {
        $osx = [System.Runtime.InteropServices.OSPlatform]::OSX
        return [System.Runtime.InteropServices.RuntimeInformation]::IsOSPlatform($osx)
    } catch {
        return $false
    }
}

function Get-EnvValue {
    param([string]$Name)
    $value = [Environment]::GetEnvironmentVariable($Name)
    if ($null -eq $value) {
        return ''
    }
    return $value
}

function Join-PathParts {
    param([string]$Base, [string[]]$Parts)
    $result = $Base
    foreach ($part in $Parts) {
        if ($part -ne '') {
            $result = Join-Path -Path $result -ChildPath $part
        }
    }
    return $result
}

function Resolve-Paths {
    $isWin = Test-IsWindowsPlatform
    $homeValue = Get-EnvValue 'HOME'
    $userProfile = Get-EnvValue 'USERPROFILE'
    if ($isWin) {
        if ($userProfile -ne '') {
            $Script:HomeDir = $userProfile
        } else {
            $Script:HomeDir = $homeValue
        }
    } else {
        if ($homeValue -ne '') {
            $Script:HomeDir = $homeValue
        } else {
            $Script:HomeDir = $userProfile
        }
    }
    if ($Script:HomeDir -eq '') {
        try {
            $Script:HomeDir = [System.Environment]::GetFolderPath('UserProfile')
        } catch {
            $Script:HomeDir = ''
        }
    }
    if ($Script:HomeDir -eq '') {
        Write-ErrorLine 'error: cannot determine home directory (HOME/USERPROFILE unset)'
        exit 2
    }

    $xdgConfig = Get-EnvValue 'XDG_CONFIG_HOME'
    $xdgData = Get-EnvValue 'XDG_DATA_HOME'
    if ($xdgConfig -ne '') {
        $Script:ConfigDir = $xdgConfig
    } elseif ($isWin) {
        $appdata = Get-EnvValue 'APPDATA'
        if ($appdata -ne '') {
            $Script:ConfigDir = $appdata
        } else {
            $Script:ConfigDir = Join-PathParts $Script:HomeDir @('AppData', 'Roaming')
        }
    } else {
        $Script:ConfigDir = Join-PathParts $Script:HomeDir @('.config')
    }

    if ($xdgData -ne '') {
        $Script:DataDir = $xdgData
    } elseif ($isWin) {
        $localAppData = Get-EnvValue 'LOCALAPPDATA'
        if ($localAppData -ne '') {
            $Script:DataDir = $localAppData
        } else {
            $Script:DataDir = Join-PathParts $Script:HomeDir @('AppData', 'Local')
        }
    } else {
        $Script:DataDir = Join-PathParts $Script:HomeDir @('.local', 'share')
    }
}

function Test-IsEditorsDir {
    param([string]$Dir)
    if ([string]::IsNullOrEmpty($Dir)) {
        return $false
    }
    $marker = Join-PathParts $Dir @('nano', 'vaeljs.nanorc')
    return [System.IO.File]::Exists($marker)
}

function Get-NearestEditorsDir {
    param([string]$Dir)
    if ([string]::IsNullOrEmpty($Dir)) {
        return ''
    }
    if (Test-IsEditorsDir $Dir) {
        return $Dir
    }
    $nested = Join-PathParts $Dir @('editors')
    if (Test-IsEditorsDir $nested) {
        return $nested
    }
    return ''
}

# Resolve $Script:SrcDir for an install run. -SourceDir/--source-dir
# (or env VAELJS_SOURCE_DIR) wins; otherwise a local checkout next to
# this script (or in the current directory, for piped runs) is used
# directly with zero network. When piped remotely with no local
# sources, shallow-clone the repo at the requested ref into a temp
# directory (removed in the finally block at the end of this script)
# and init only the submodules for the selected editors.
# -Help/-List/-Uninstall never clone: uninstall needs no sources.
function Resolve-SourceDir {
    if ($Script:HelpRequested -or $Script:ListOnly -or $Script:Uninstall) {
        return
    }
    if ([string]::IsNullOrEmpty($Script:RefValue)) {
        $envRef = Get-EnvValue 'VAELJS_REF'
        if ($envRef -ne '') {
            $Script:RefValue = $envRef
        } else {
            $Script:RefValue = 'dev'
        }
    }
    if ([string]::IsNullOrEmpty($Script:RepoValue)) {
        $envRepo = Get-EnvValue 'VAELJS_REPO'
        if ($envRepo -ne '') {
            $Script:RepoValue = $envRepo
        } else {
            $Script:RepoValue = 'https://github.com/vaelworks/vaeljs.git'
        }
    }
    if ([string]::IsNullOrEmpty($Script:SourceDirValue)) {
        $Script:SourceDirValue = Get-EnvValue 'VAELJS_SOURCE_DIR'
    }
    if (-not [string]::IsNullOrEmpty($Script:SourceDirValue)) {
        $candidate = $Script:SourceDirValue
        if (-not [System.IO.Path]::IsPathRooted($candidate)) {
            $candidate = Join-PathParts (Get-Location).Path @($candidate)
        }
        $foundDir = Get-NearestEditorsDir $candidate
        if ($foundDir -eq '') {
            Write-ErrorLine "error: --source-dir '$($Script:SourceDirValue)' is not an editors directory (expected nano/vaeljs.nanorc under it or under it/editors)"
            exit 1
        }
        $Script:SrcDir = $foundDir
        return
    }
    $localDir = Get-NearestEditorsDir $Script:SrcDir
    if ($localDir -ne '') {
        $Script:SrcDir = $localDir
        return
    }
    $cwdDir = Get-NearestEditorsDir (Get-Location).Path
    if ($cwdDir -ne '') {
        $Script:SrcDir = $cwdDir
        return
    }
    $gitCommand = Get-Command 'git' -ErrorAction SilentlyContinue
    if ($null -eq $gitCommand) {
        Write-ErrorLine 'error: git is required to install from a remote script (or pass --source-dir <dir>)'
        exit 1
    }
    $tmpRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("vaeljs-editors-" + [System.Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmpRoot | Out-Null
    $Script:CloneDir = $tmpRoot
    $repoDir = Join-PathParts $tmpRoot @('repo')
    Write-Log "cloning $($Script:RepoValue) at $($Script:RefValue) ..."
    & git clone --depth 1 --branch $Script:RefValue $Script:RepoValue $repoDir
    if ($LASTEXITCODE -ne 0) {
        Write-ErrorLine "error: failed to clone $($Script:RepoValue) at $($Script:RefValue)"
        exit 1
    }
    foreach ($cloneEditorName in $Script:EditorsSelected) {
        if (@('neovim', 'zed', 'fresh', 'vscode', 'visual-studio', 'helix', 'ttt') -contains $cloneEditorName) {
            & git -C $repoDir submodule update --init --depth 1 "editors/$cloneEditorName"
            if ($LASTEXITCODE -ne 0) {
                Write-ErrorLine "error: failed to init submodule editors/$cloneEditorName"
                exit 1
            }
        }
    }
    $Script:SrcDir = Join-PathParts $repoDir @('editors')
    if (-not (Test-IsEditorsDir $Script:SrcDir)) {
        Write-ErrorLine "error: cloned repository does not contain editors/nano/vaeljs.nanorc: $($Script:SrcDir)"
        exit 1
    }
}

function Get-BatConfigDir {
    $batConfig = Get-EnvValue 'BAT_CONFIG_DIR'
    if ($batConfig -ne '') {
        return $batConfig
    }
    return (Join-PathParts $Script:ConfigDir @('bat'))
}

function Get-NeovimTarget {
    if (Test-IsWindowsPlatform) {
        return (Join-PathParts $Script:DataDir @('nvim-data', 'site', 'pack', 'vaeljs', 'start', 'vaeljs.nvim'))
    }
    return (Join-PathParts $Script:DataDir @('nvim', 'site', 'pack', 'vaeljs', 'start', 'vaeljs.nvim'))
}

function Get-VimTarget {
    if (Test-IsWindowsPlatform) {
        return (Join-PathParts $Script:HomeDir @('vimfiles', 'pack', 'vaeljs', 'start', 'vaeljs-vim'))
    }
    return (Join-PathParts $Script:HomeDir @('.vim', 'pack', 'vaeljs', 'start', 'vaeljs-vim'))
}

function Get-VisualStudioTarget {
    return (Join-PathParts $Script:HomeDir @('.vs', 'Extensions', 'vaeljs'))
}

function Get-ZedTarget {
    if (Test-IsWindowsPlatform) {
        return (Join-PathParts $Script:DataDir @('Zed', 'extensions', 'dev', 'vaeljs'))
    }
    $xdgData = Get-EnvValue 'XDG_DATA_HOME'
    if ((Test-IsMacOSPlatform) -and ($xdgData -eq '')) {
        return (Join-PathParts $Script:HomeDir @('Library', 'Application Support', 'Zed', 'extensions', 'dev', 'vaeljs'))
    }
    return (Join-PathParts $Script:DataDir @('zed', 'extensions', 'dev', 'vaeljs'))
}

function Get-EditorTargetPath {
    param([string]$Name)
    switch ($Name) {
        'bat' {
            return (Join-PathParts (Get-BatConfigDir) @('syntaxes', 'VaelJS.sublime-syntax'))
        }
        'emacs' {
            return (Join-PathParts $Script:ConfigDir @('emacs', 'site-lisp', 'vaeljs-mode.el'))
        }
        'fresh' {
            return (Join-PathParts $Script:ConfigDir @('fresh', 'packages', 'vaeljs-fresh'))
        }
        'helix' {
            return (Join-PathParts $Script:ConfigDir @('helix', 'languages.toml'))
        }
        'jetbrains' {
            return (Join-PathParts $Script:ConfigDir @('vaeljs-textmate-bundle'))
        }
        'nano' {
            $nanorc = Join-PathParts $Script:HomeDir @('.nanorc')
            $syntax = Join-PathParts $Script:HomeDir @('.nano', 'vaeljs.nanorc')
            return "$nanorc (syntax: $syntax)"
        }
        'neovim' {
            return (Get-NeovimTarget)
        }
        'openidea' {
            return (Join-PathParts $Script:ConfigDir @('openidea', 'vaeljs'))
        }
        'ttt' {
            return (Join-PathParts $Script:ConfigDir @('ttt', 'plugins', 'ttt-vaeljs'))
        }
        'vi' {
            return (Join-PathParts $Script:HomeDir @('.exrc'))
        }
        'vim' {
            return (Get-VimTarget)
        }
        'visual-studio' {
            return (Get-VisualStudioTarget)
        }
        'vscode' {
            $vscodeSrc = Join-PathParts $Script:SrcDir @('vscode')
            return "$vscodeSrc (via: code --install-extension vaelworks.vaeljs)"
        }
        'zed' {
            return (Get-ZedTarget)
        }
        default {
            return ''
        }
    }
}

function Print-List {
    foreach ($name in $AllEditors) {
        Write-Log "$name`: $(Get-EditorTargetPath $name)"
    }
}

# --- Editor selection ------------------------------------------------------

function Add-Editor {
    param([string]$Name)
    if (-not $Script:EditorsSelected.Contains($Name)) {
        [void]$Script:EditorsSelected.Add($Name)
    }
}

function Add-EditorsCsv {
    param([string]$Csv)
    if (($null -eq $Csv) -or ($Csv.Trim() -eq '')) {
        Exit-UsageError "--editor requires a value"
    }
    $tokens = $Csv.Split(',')
    foreach ($rawToken in $tokens) {
        $token = $rawToken.Trim().ToLowerInvariant()
        if ($token -eq '') {
            Exit-UsageError "empty editor name in: $Csv"
        }
        if ($token -eq 'all') {
            foreach ($name in $AllEditors) {
                Add-Editor $name
            }
        } elseif ($AllEditors -contains $token) {
            Add-Editor $token
        } else {
            Exit-UsageError "unknown editor: $token (supported: $($AllEditors -join ' ') all)"
        }
    }
}

# --- Filesystem helpers ----------------------------------------------------

function Get-PathItemOrNull {
    param([string]$Path)
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
    if ($null -eq $item) {
        return $null
    }
    return $item
}

function Test-IsLinkItem {
    param($Item)
    if ($null -eq $Item) {
        return $false
    }
    # ReparsePoint covers symlinks and junctions on both Windows
    # PowerShell 5.1 and pwsh 7+ (LinkType is .NET Core-only).
    try {
        return (($Item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0)
    } catch {
        return $false
    }
}

# Remove-LinkItem <path> [<item>] — unlink a reparse point (symlink or
# junction). Remove-Item mishandles directory symlinks/junctions on
# Windows PowerShell 5.1, so use the .NET deletes directly: directory
# links via [System.IO.Directory]::Delete, file links via
# [System.IO.File]::Delete. Never recurses into the link target.
function Remove-LinkItem {
    param(
        [string]$Path,
        $Item = $null
    )
    if ($null -eq $Item) {
        $Item = Get-PathItemOrNull $Path
    }
    if (($null -ne $Item) -and $Item.PSIsContainer) {
        [System.IO.Directory]::Delete($Path)
    } else {
        [System.IO.File]::Delete($Path)
    }
}

function Ensure-ParentDir {
    param([string]$Path)
    $parent = [System.IO.Path]::GetDirectoryName($Path)
    if (($null -eq $parent) -or ($parent -eq '')) {
        return
    }
    if ($Script:DryRun) {
        Write-DryLog "mkdir -p $parent"
    } else {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
}

function Test-FileIdentical {
    param([string]$Source, [string]$Dest)
    try {
        $sourceHash = (Get-FileHash -LiteralPath $Source -Algorithm SHA256).Hash
        $destHash = (Get-FileHash -LiteralPath $Dest -Algorithm SHA256).Hash
        return ($sourceHash -eq $destHash)
    } catch {
        return $false
    }
}

# Copy-FileItem <src> <dest> [-Managed]
# A managed copy (inside a .vaeljs-managed dir) may overwrite freely; a
# standalone copy must be identical or -Force must be set.
function Copy-FileItem {
    param(
        [string]$Source,
        [string]$Dest,
        [switch]$Managed
    )
    if (-not [System.IO.File]::Exists($Source)) {
        Write-ErrorLine "error: source not found: $Source"
        exit 1
    }
    if ($Script:DryRun) {
        Write-DryLog "copy $Source -> $Dest"
        return
    }
    $destItem = Get-PathItemOrNull $Dest
    if ($null -ne $destItem) {
        if (Test-IsLinkItem $destItem) {
            # Never follow a symlink when writing: replace the link itself.
            Remove-LinkItem $Dest $destItem
        } elseif ($destItem.PSIsContainer) {
            if ($Script:Force) {
                Remove-Item -LiteralPath $Dest -Recurse -Force | Out-Null
            } else {
                Exit-ClobberError "target is a directory: $Dest"
            }
        } elseif ((-not $Managed) -and (-not $Script:Force)) {
            if (Test-FileIdentical $Source $Dest) {
                Write-Log "already up to date: $Dest"
                return
            }
            Exit-ClobberError "target exists with different content: $Dest"
        }
    }
    Ensure-ParentDir $Dest
    Copy-Item -LiteralPath $Source -Destination $Dest -Force | Out-Null
    Write-Log "copy $Source -> $Dest"
}

# Copy-Tree <src-dir> <dest-dir> — recursive, never copies .git.
function Copy-Tree {
    param([string]$Source, [string]$Dest)
    if (-not [System.IO.Directory]::Exists($Source)) {
        Write-ErrorLine "error: source directory not found: $Source"
        exit 1
    }
    if ($Script:DryRun) {
        Write-DryLog "copy directory $Source -> $Dest (excluding .git)"
        return
    }
    New-Item -ItemType Directory -Force -Path $Dest | Out-Null
    # Normalize both the source root and each item's full path before
    # deriving the relative path, so separator/case differences cannot
    # corrupt the prefix calculation; then filter .git on the relative
    # path itself ((^|[\\/])\.git([\\/]|$)).
    $normalizedSource = [System.IO.Path]::GetFullPath($Source)
    $sourcePrefix = $normalizedSource.TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar) + [System.IO.Path]::DirectorySeparatorChar
    $emptyDirs = Get-ChildItem -LiteralPath $Source -Recurse -Directory -Force -ErrorAction SilentlyContinue
    foreach ($dir in $emptyDirs) {
        $fullPath = [System.IO.Path]::GetFullPath($dir.FullName)
        $relative = $fullPath.Substring($sourcePrefix.Length)
        if ($relative -match '(^|[\\/])\.git([\\/]|$)') {
            continue
        }
        $destPath = [System.IO.Path]::Combine($Dest, $relative)
        New-Item -ItemType Directory -Force -Path $destPath | Out-Null
    }
    $files = Get-ChildItem -LiteralPath $Source -Recurse -File -Force -ErrorAction SilentlyContinue
    foreach ($file in $files) {
        $fullPath = [System.IO.Path]::GetFullPath($file.FullName)
        $relative = $fullPath.Substring($sourcePrefix.Length)
        if ($relative -match '(^|[\\/])\.git([\\/]|$)') {
            continue
        }
        $destPath = [System.IO.Path]::Combine($Dest, $relative)
        $destItem = Get-PathItemOrNull $destPath
        if (($null -ne $destItem) -and (Test-IsLinkItem $destItem)) {
            Remove-LinkItem $destPath $destItem
        }
        Ensure-ParentDir $destPath
        Copy-Item -LiteralPath $file.FullName -Destination $destPath -Force | Out-Null
    }
    Write-Log "copy directory $Source -> $Dest"
}

function Assert-ManagedDir {
    param([string]$Target)
    if ($Script:DryRun) {
        return
    }
    $item = Get-PathItemOrNull $Target
    if ($null -eq $item) {
        return
    }
    if (Test-IsLinkItem $item) {
        if ($Script:Force) {
            Remove-LinkItem $Target $item
            return
        }
        Exit-ClobberError "target is a symlink: $Target"
    }
    if (-not $item.PSIsContainer) {
        if ($Script:Force) {
            Remove-Item -LiteralPath $Target -Force | Out-Null
            return
        }
        Exit-ClobberError "target exists and is not a directory: $Target"
    }
    $marker = Join-PathParts $Target @('.vaeljs-managed')
    if ((-not $Script:Force) -and (-not [System.IO.File]::Exists($marker))) {
        $child = Get-ChildItem -LiteralPath $Target -Force -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($null -ne $child) {
            Exit-ClobberError "target directory exists and is not managed by vaeljs (no .vaeljs-managed marker): $Target"
        }
    }
}

function Write-Marker {
    param([string]$Target)
    if ($Script:DryRun) {
        Write-DryLog "write marker $(Join-PathParts $Target @('.vaeljs-managed'))"
        return
    }
    New-Item -ItemType Directory -Force -Path $Target | Out-Null
    $marker = Join-PathParts $Target @('.vaeljs-managed')
    $encoding = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($marker, "managed by vaeljs editor installers`n", $encoding)
}

function Remove-FileTarget {
    param([string]$Target)
    if ($Script:DryRun) {
        Write-DryLog "remove file $Target"
        return
    }
    $item = Get-PathItemOrNull $Target
    if ($null -eq $item) {
        Write-Log "not installed: $Target"
        return
    }
    if ($item.PSIsContainer -and -not (Test-IsLinkItem $item)) {
        Write-ErrorLine "skip: $Target is a directory (not removing)"
        return
    }
    if (Test-IsLinkItem $item) {
        Remove-LinkItem $Target $item
    } else {
        Remove-Item -LiteralPath $Target -Force | Out-Null
    }
    Write-Log "removed: $Target"
}

function Remove-ManagedDir {
    param([string]$EditorName, [string]$Target)
    if ($Script:DryRun) {
        Write-DryLog "remove directory $Target"
        return
    }
    $item = Get-PathItemOrNull $Target
    if ($null -eq $item) {
        Write-Log "not installed: $Target"
        return
    }
    if (Test-IsLinkItem $item) {
        Remove-LinkItem $Target $item
        Write-Log "removed: $Target"
        return
    }
    if (-not $item.PSIsContainer) {
        if ($Script:Force) {
            Remove-Item -LiteralPath $Target -Force | Out-Null
            Write-Log "removed: $Target"
        } else {
            Write-ErrorLine "skip: $EditorName ($Target is not a managed directory; pass --force to remove)"
        }
        return
    }
    if (($Target -eq '') -or ($Target -eq '/') -or ($Target -eq $Script:HomeDir)) {
        Write-ErrorLine "error: refusing to remove unsafe path: $Target"
        exit 1
    }
    $marker = Join-PathParts $Target @('.vaeljs-managed')
    if ((-not [System.IO.File]::Exists($marker)) -and (-not $Script:Force)) {
        Write-ErrorLine "skip: $EditorName ($Target has no .vaeljs-managed marker; pass --force to remove)"
        return
    }
    Remove-Item -LiteralPath $Target -Recurse -Force | Out-Null
    Write-Log "removed: $Target"
}

# --- Managed config blocks -------------------------------------------------
# Install-ManagedBlock replaces the block in place if the markers exist,
# otherwise appends it (with a blank-line separator). User lines outside
# the block are kept, so running twice yields a byte-identical file with
# exactly one block.

function Read-FileLines {
    param([string]$Path)
    if (-not [System.IO.File]::Exists($Path)) {
        return @()
    }
    $lines = [System.IO.File]::ReadAllLines($Path)
    if ($null -eq $lines) {
        return @()
    }
    return @($lines)
}

function Write-FileLines {
    param([string]$Path, [string[]]$Lines)
    Ensure-ParentDir $Path
    $item = Get-PathItemOrNull $Path
    if (($null -ne $item) -and (Test-IsLinkItem $item)) {
        # Replace the link itself; never follow it when writing.
        Remove-LinkItem $Path $item
    }
    $encoding = New-Object System.Text.UTF8Encoding($false)
    if (($null -eq $Lines) -or ($Lines.Count -eq 0)) {
        [System.IO.File]::WriteAllText($Path, '', $encoding)
        return
    }
    $text = ([string]::Join("`n", $Lines)) + "`n"
    [System.IO.File]::WriteAllText($Path, $text, $encoding)
}

function Find-LineIndex {
    param([string[]]$Lines, [string]$Marker, [int]$StartAt)
    for ($i = $StartAt; $i -lt $Lines.Count; $i++) {
        if ($Lines[$i] -eq $Marker) {
            return $i
        }
    }
    return -1
}

function Install-ManagedBlock {
    param(
        [string]$File,
        [string]$StartMarker,
        [string]$EndMarker,
        [string[]]$BodyLines
    )
    if ($Script:DryRun) {
        Write-DryLog "update managed block in $File"
        return
    }
    $lines = @(Read-FileLines $File)
    $startIndex = Find-LineIndex $lines $StartMarker 0
    # The end marker must come strictly after the start marker.
    $endIndex = -1
    if ($startIndex -ge 0) {
        $endIndex = Find-LineIndex $lines $EndMarker ($startIndex + 1)
    }
    $endIndexAny = Find-LineIndex $lines $EndMarker 0

    $result = New-Object System.Collections.ArrayList
    if (($startIndex -ge 0) -and ($endIndex -ge 0)) {
        for ($i = 0; $i -lt $startIndex; $i++) {
            [void]$result.Add($lines[$i])
        }
        [void]$result.Add($StartMarker)
        foreach ($bodyLine in $BodyLines) {
            [void]$result.Add($bodyLine)
        }
        [void]$result.Add($EndMarker)
        for ($i = $endIndex + 1; $i -lt $lines.Count; $i++) {
            [void]$result.Add($lines[$i])
        }
    } elseif (($startIndex -lt 0) -and ($endIndexAny -lt 0)) {
        foreach ($line in $lines) {
            [void]$result.Add($line)
        }
        if ($lines.Count -gt 0) {
            [void]$result.Add('')
        }
        [void]$result.Add($StartMarker)
        foreach ($bodyLine in $BodyLines) {
            [void]$result.Add($bodyLine)
        }
        [void]$result.Add($EndMarker)
    } else {
        if (-not $Script:Force) {
            Exit-ClobberError "managed block markers in $File are incomplete (found only one of start/end markers)"
        }
        # -Force: remove ONLY the orphaned/dangling marker line(s), never
        # user lines. An end-only marker loses just that end line (every
        # line before and after it is preserved — never discard
        # 0..$endIndex-1); a dangling start marker loses just that start
        # line. Then append a fresh block.
        $skipStart = -1
        $skipEnd = -1
        if ($startIndex -ge 0) {
            $skipStart = $startIndex
        }
        if ($endIndexAny -ge 0) {
            if (($startIndex -lt 0) -or ($endIndexAny -lt $startIndex)) {
                $skipEnd = $endIndexAny
            }
        }
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if (($i -ne $skipStart) -and ($i -ne $skipEnd)) {
                [void]$result.Add($lines[$i])
            }
        }
        if ($result.Count -gt 0) {
            [void]$result.Add('')
        }
        [void]$result.Add($StartMarker)
        foreach ($bodyLine in $BodyLines) {
            [void]$result.Add($bodyLine)
        }
        [void]$result.Add($EndMarker)
    }

    $resultLines = [string[]]$result.ToArray([string])
    Write-FileLines $File $resultLines
    Write-Log "update managed block in $File"
}

function Remove-ManagedBlock {
    param(
        [string]$File,
        [string]$StartMarker,
        [string]$EndMarker
    )
    if ($Script:DryRun) {
        Write-DryLog "remove managed block from $File"
        return
    }
    $item = Get-PathItemOrNull $File
    if ($null -eq $item) {
        Write-Log "not installed: $File"
        return
    }
    if ((Test-IsLinkItem $item) -and (-not [System.IO.File]::Exists($File))) {
        # Dangling symlink: unlink the link itself, never read through it.
        Remove-LinkItem $File $item
        Write-Log "not installed: $File"
        return
    }
    $lines = @(Read-FileLines $File)
    $startIndex = Find-LineIndex $lines $StartMarker 0
    if ($startIndex -lt 0) {
        Write-Log "no managed block in $File"
        return
    }
    # The end marker must come strictly after the start marker.
    $endIndex = Find-LineIndex $lines $EndMarker ($startIndex + 1)
    if ($endIndex -lt 0) {
        if (-not $Script:Force) {
            Write-ErrorLine "error: managed block in $File has a start marker with no matching end marker after it; refusing to remove it; pass --force to remove only the dangling start marker"
            exit 1
        }
        # -Force: remove ONLY the dangling start-marker line; never
        # delete user lines after it (to EOF).
        $forcedResult = New-Object System.Collections.ArrayList
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if ($i -ne $startIndex) {
                [void]$forcedResult.Add($lines[$i])
            }
        }
        $forcedHasContent = $false
        foreach ($line in $forcedResult) {
            if ($line.Trim() -ne '') {
                $forcedHasContent = $true
                break
            }
        }
        if ($forcedHasContent) {
            $forcedLines = [string[]]$forcedResult.ToArray([string])
            Write-FileLines $File $forcedLines
        } else {
            $existingForced = Get-PathItemOrNull $File
            if ($null -ne $existingForced) {
                if (Test-IsLinkItem $existingForced) {
                    Remove-LinkItem $File $existingForced
                } else {
                    Remove-Item -LiteralPath $File -Force | Out-Null
                }
            }
        }
        Write-Log "remove managed block from $File"
        return
    }

    # Match install.sh's pendingBlank logic: blank lines are deferred,
    # a blank separator immediately before a removed block is dropped,
    # and trailing blank lines at EOF are preserved.
    $result = New-Object System.Collections.ArrayList
    $inBlock = $false
    $pendingBlank = $false
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        if ($inBlock) {
            if ($line -eq $EndMarker) {
                $inBlock = $false
            }
            continue
        }
        if ($line -eq $StartMarker) {
            $inBlock = $true
            $pendingBlank = $false
            continue
        }
        if ($pendingBlank) {
            [void]$result.Add('')
            $pendingBlank = $false
        }
        if ($line -eq '') {
            $pendingBlank = $true
            continue
        }
        [void]$result.Add($line)
    }
    if ($pendingBlank) {
        [void]$result.Add('')
    }

    $hasContent = $false
    foreach ($line in $result) {
        if ($line.Trim() -ne '') {
            $hasContent = $true
            break
        }
    }
    if ($hasContent) {
        $resultLines = [string[]]$result.ToArray([string])
        Write-FileLines $File $resultLines
    } else {
        $existing = Get-PathItemOrNull $File
        if ($null -ne $existing) {
            if (Test-IsLinkItem $existing) {
                Remove-LinkItem $File $existing
            } else {
                Remove-Item -LiteralPath $File -Force | Out-Null
            }
        }
    }
    Write-Log "remove managed block from $File"
}

function Rebuild-BatCache {
    $cfgDir = Get-BatConfigDir
    if ($Script:DryRun) {
        Write-DryLog "BAT_CONFIG_DIR=$cfgDir bat cache --build"
        return
    }
    $batCommand = Get-Command 'bat' -ErrorAction SilentlyContinue
    if ($null -ne $batCommand) {
        # Capture the raw value ($null when originally unset) so the
        # finally block can restore "unset" instead of leaving an
        # empty-string variable behind.
        $oldValue = [Environment]::GetEnvironmentVariable('BAT_CONFIG_DIR')
        try {
            [Environment]::SetEnvironmentVariable('BAT_CONFIG_DIR', $cfgDir)
            & bat cache --build | Out-Null
        } catch {
            # Never fail the install because the cache rebuild failed.
        } finally {
            if ($null -eq $oldValue) {
                Remove-Item Env:BAT_CONFIG_DIR -ErrorAction SilentlyContinue
                [Environment]::SetEnvironmentVariable('BAT_CONFIG_DIR', $null)
            } else {
                [Environment]::SetEnvironmentVariable('BAT_CONFIG_DIR', $oldValue)
            }
        }
        Write-Log "bat cache --build (BAT_CONFIG_DIR=$cfgDir)"
    }
}

# --- Per-editor install/uninstall -----------------------------------------

function Install-Bat {
    $dest = Join-PathParts (Get-BatConfigDir) @('syntaxes', 'VaelJS.sublime-syntax')
    Copy-FileItem (Join-PathParts $Script:SrcDir @('bat', 'VaelJS.sublime-syntax')) $dest
    Rebuild-BatCache
}
function Uninstall-Bat {
    $dest = Join-PathParts (Get-BatConfigDir) @('syntaxes', 'VaelJS.sublime-syntax')
    Remove-FileTarget $dest
    Rebuild-BatCache
}

function Install-Emacs {
    $dest = Join-PathParts $Script:ConfigDir @('emacs', 'site-lisp', 'vaeljs-mode.el')
    Copy-FileItem (Join-PathParts $Script:SrcDir @('emacs', 'vaeljs-mode.el')) $dest
}
function Uninstall-Emacs {
    $dest = Join-PathParts $Script:ConfigDir @('emacs', 'site-lisp', 'vaeljs-mode.el')
    Remove-FileTarget $dest
}

function Install-Fresh {
    $target = Join-PathParts $Script:ConfigDir @('fresh', 'packages', 'vaeljs-fresh')
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('fresh', 'package.json')) (Join-PathParts $target @('package.json')) -Managed
    Copy-Tree (Join-PathParts $Script:SrcDir @('fresh', 'grammars')) (Join-PathParts $target @('grammars'))
    Write-Marker $target
}
function Uninstall-Fresh {
    Remove-ManagedDir 'fresh' (Join-PathParts $Script:ConfigDir @('fresh', 'packages', 'vaeljs-fresh'))
}

function Install-Helix {
    $bodySource = Join-PathParts $Script:SrcDir @('helix', 'languages.toml')
    if (-not [System.IO.File]::Exists($bodySource)) {
        Write-ErrorLine "error: source not found: $bodySource"
        exit 1
    }
    $body = @(Read-FileLines $bodySource)
    $dest = Join-PathParts $Script:ConfigDir @('helix', 'languages.toml')
    Install-ManagedBlock $dest '# >>> vaeljs >>>' '# <<< vaeljs <<<' $body
}
function Uninstall-Helix {
    $dest = Join-PathParts $Script:ConfigDir @('helix', 'languages.toml')
    Remove-ManagedBlock $dest '# >>> vaeljs >>>' '# <<< vaeljs <<<'
}

function Install-Jetbrains {
    $target = Join-PathParts $Script:ConfigDir @('vaeljs-textmate-bundle')
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('jetbrains', 'package.json')) (Join-PathParts $target @('package.json')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('jetbrains', 'syntaxes', 'vaeljs.tmLanguage.json')) (Join-PathParts $target @('syntaxes', 'vaeljs.tmLanguage.json')) -Managed
    Write-Marker $target
}
function Uninstall-Jetbrains {
    Remove-ManagedDir 'jetbrains' (Join-PathParts $Script:ConfigDir @('vaeljs-textmate-bundle'))
}

function Install-Nano {
    $dest = Join-PathParts $Script:HomeDir @('.nano', 'vaeljs.nanorc')
    Copy-FileItem (Join-PathParts $Script:SrcDir @('nano', 'vaeljs.nanorc')) $dest
    $body = [string[]]@('include "~/.nano/vaeljs.nanorc"')
    $nanorc = Join-PathParts $Script:HomeDir @('.nanorc')
    Install-ManagedBlock $nanorc '# >>> vaeljs >>>' '# <<< vaeljs <<<' $body
}
function Uninstall-Nano {
    $dest = Join-PathParts $Script:HomeDir @('.nano', 'vaeljs.nanorc')
    Remove-FileTarget $dest
    $nanorc = Join-PathParts $Script:HomeDir @('.nanorc')
    Remove-ManagedBlock $nanorc '# >>> vaeljs >>>' '# <<< vaeljs <<<'
}

function Install-Neovim {
    $target = Get-NeovimTarget
    Assert-ManagedDir $target
    foreach ($sub in @('after', 'ftdetect', 'lua', 'plugin', 'syntax')) {
        $subSrc = Join-PathParts $Script:SrcDir @('neovim', $sub)
        if ([System.IO.Directory]::Exists($subSrc)) {
            Copy-Tree $subSrc (Join-PathParts $target @($sub))
        }
    }
    Write-Marker $target
}
function Uninstall-Neovim {
    Remove-ManagedDir 'neovim' (Get-NeovimTarget)
}

function Install-OpenIdea {
    $target = Join-PathParts $Script:ConfigDir @('openidea', 'vaeljs')
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('openidea', 'vaeljs.toml')) (Join-PathParts $target @('vaeljs.toml')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('openidea', 'vaeljs-js.toml')) (Join-PathParts $target @('vaeljs-js.toml')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('openidea', 'syntaxes', 'vaeljs.tmLanguage.json')) (Join-PathParts $target @('syntaxes', 'vaeljs.tmLanguage.json')) -Managed
    Write-Marker $target
}
function Uninstall-OpenIdea {
    Remove-ManagedDir 'openidea' (Join-PathParts $Script:ConfigDir @('openidea', 'vaeljs'))
}

function Install-Ttt {
    $target = Join-PathParts $Script:ConfigDir @('ttt', 'plugins', 'ttt-vaeljs')
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('ttt', 'plugin.ttt.json')) (Join-PathParts $target @('plugin.ttt.json')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('ttt', 'init.lua')) (Join-PathParts $target @('init.lua')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('ttt', 'vaeljs.tmLanguage.json')) (Join-PathParts $target @('vaeljs.tmLanguage.json')) -Managed
    Write-Marker $target
    # Keep the grammar available even before the plugin is approved: the
    # plugin copies the identical file here itself on approval.
    $dest = Join-PathParts $Script:ConfigDir @('ttt', 'grammars', 'vaeljs.tmLanguage.json')
    Copy-FileItem (Join-PathParts $Script:SrcDir @('ttt', 'vaeljs.tmLanguage.json')) $dest
}
function Uninstall-Ttt {
    Remove-ManagedDir 'ttt' (Join-PathParts $Script:ConfigDir @('ttt', 'plugins', 'ttt-vaeljs'))
    $dest = Join-PathParts $Script:ConfigDir @('ttt', 'grammars', 'vaeljs.tmLanguage.json')
    Remove-FileTarget $dest
}

function Install-Vi {
    $bodySource = Join-PathParts $Script:SrcDir @('vi', 'vaeljs.exrc')
    if (-not [System.IO.File]::Exists($bodySource)) {
        Write-ErrorLine "error: source not found: $bodySource"
        exit 1
    }
    $body = @(Read-FileLines $bodySource)
    $dest = Join-PathParts $Script:HomeDir @('.exrc')
    Install-ManagedBlock $dest '" # >>> vaeljs >>>' '" # <<< vaeljs <<<' $body
}
function Uninstall-Vi {
    $dest = Join-PathParts $Script:HomeDir @('.exrc')
    Remove-ManagedBlock $dest '" # >>> vaeljs >>>' '" # <<< vaeljs <<<'
}

function Install-Vim {
    $target = Get-VimTarget
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('vim', 'ftdetect', 'vaeljs.vim')) (Join-PathParts $target @('ftdetect', 'vaeljs.vim')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('vim', 'syntax', 'vaeljs.vim')) (Join-PathParts $target @('syntax', 'vaeljs.vim')) -Managed
    Write-Marker $target
}
function Uninstall-Vim {
    Remove-ManagedDir 'vim' (Get-VimTarget)
}

function Install-VisualStudio {
    if (-not (Test-IsWindowsPlatform)) {
        Write-Log 'skip: visual-studio (Windows only)'
        return
    }
    $target = Get-VisualStudioTarget
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('visual-studio', 'Grammars', 'vaeljs.tmLanguage.json')) (Join-PathParts $target @('Grammars', 'vaeljs.tmLanguage.json')) -Managed
    Copy-FileItem (Join-PathParts $Script:SrcDir @('visual-studio', 'Grammars', 'language-configuration.json')) (Join-PathParts $target @('Grammars', 'language-configuration.json')) -Managed
    Write-Marker $target
}
function Uninstall-VisualStudio {
    if (-not (Test-IsWindowsPlatform)) {
        Write-Log 'skip: visual-studio (Windows only)'
        return
    }
    Remove-ManagedDir 'visual-studio' (Get-VisualStudioTarget)
}

function Install-VsCode {
    $pnpmCommand = Get-Command 'pnpm' -ErrorAction SilentlyContinue
    $codeCommand = Get-Command 'code' -ErrorAction SilentlyContinue
    $packageJson = Join-PathParts $Script:SrcDir @('vscode', 'package.json')
    if (($null -eq $pnpmCommand) -or ($null -eq $codeCommand) -or (-not [System.IO.File]::Exists($packageJson))) {
        Write-Log 'skip: vscode (requires pnpm and code on PATH)'
        return
    }
    $vscodeDir = Join-PathParts $Script:SrcDir @('vscode')
    if ($Script:DryRun) {
        Write-DryLog "cd $vscodeDir && pnpm install && pnpm package"
        if ($Script:Force) {
            Write-DryLog 'code --install-extension <vsix> --force'
        } else {
            Write-DryLog 'code --install-extension <vsix>'
        }
        return
    }
    Push-Location $vscodeDir
    try {
        & pnpm install
        if ($LASTEXITCODE -ne 0) {
            Write-ErrorLine 'error: pnpm install failed for vscode'
            exit 1
        }
        & pnpm package
        if ($LASTEXITCODE -ne 0) {
            Write-ErrorLine 'error: pnpm package failed for vscode'
            exit 1
        }
        $vsixFile = Get-ChildItem -LiteralPath $vscodeDir -Filter '*.vsix' -File -ErrorAction SilentlyContinue |
            Sort-Object -Property LastWriteTime -Descending | Select-Object -First 1
        if ($null -eq $vsixFile) {
            Write-ErrorLine "error: vscode package produced no .vsix in $vscodeDir"
            exit 1
        }
        if ($Script:Force) {
            & code --install-extension $vsixFile.FullName --force
        } else {
            & code --install-extension $vsixFile.FullName
        }
        if ($LASTEXITCODE -ne 0) {
            Write-ErrorLine 'error: code --install-extension failed for vscode'
            exit 1
        }
        Write-Log "copy $vscodeDir -> vscode extension vaelworks.vaeljs ($($vsixFile.FullName))"
    } finally {
        Pop-Location
    }
}
function Uninstall-VsCode {
    $codeCommand = Get-Command 'code' -ErrorAction SilentlyContinue
    if ($null -eq $codeCommand) {
        Write-Log 'skip: vscode (requires code on PATH)'
        return
    }
    if ($Script:DryRun) {
        Write-DryLog 'code --uninstall-extension vaelworks.vaeljs'
        return
    }
    try {
        & code --uninstall-extension vaelworks.vaeljs | Out-Null
    } catch {
        # Removal is best-effort, matching install.sh.
    }
    Write-Log 'removed: vscode extension vaelworks.vaeljs'
}

function Install-Zed {
    $target = Get-ZedTarget
    Assert-ManagedDir $target
    Copy-FileItem (Join-PathParts $Script:SrcDir @('zed', 'extension.toml')) (Join-PathParts $target @('extension.toml')) -Managed
    Copy-Tree (Join-PathParts $Script:SrcDir @('zed', 'languages')) (Join-PathParts $target @('languages'))
    Write-Marker $target
}
function Uninstall-Zed {
    Remove-ManagedDir 'zed' (Get-ZedTarget)
}

function Install-Editor {
    param([string]$Name)
    switch ($Name) {
        'bat' { Install-Bat }
        'emacs' { Install-Emacs }
        'fresh' { Install-Fresh }
        'helix' { Install-Helix }
        'jetbrains' { Install-Jetbrains }
        'nano' { Install-Nano }
        'neovim' { Install-Neovim }
        'openidea' { Install-OpenIdea }
        'ttt' { Install-Ttt }
        'vi' { Install-Vi }
        'vim' { Install-Vim }
        'visual-studio' { Install-VisualStudio }
        'vscode' { Install-VsCode }
        'zed' { Install-Zed }
        default { Exit-UsageError "unknown editor: $Name" }
    }
}

function Uninstall-Editor {
    param([string]$Name)
    switch ($Name) {
        'bat' { Uninstall-Bat }
        'emacs' { Uninstall-Emacs }
        'fresh' { Uninstall-Fresh }
        'helix' { Uninstall-Helix }
        'jetbrains' { Uninstall-Jetbrains }
        'nano' { Uninstall-Nano }
        'neovim' { Uninstall-Neovim }
        'openidea' { Uninstall-OpenIdea }
        'ttt' { Uninstall-Ttt }
        'vi' { Uninstall-Vi }
        'vim' { Uninstall-Vim }
        'visual-studio' { Uninstall-VisualStudio }
        'vscode' { Uninstall-VsCode }
        'zed' { Uninstall-Zed }
        default { Exit-UsageError "unknown editor: $Name" }
    }
}

# --- Argument parsing ------------------------------------------------------

foreach ($editorValue in $Editor) {
    Add-EditorsCsv $editorValue
}

$remaining = @()
if ($null -ne $RemainingArgs) {
    $remaining = @($RemainingArgs)
}

$index = 0
while ($index -lt $remaining.Count) {
    $token = [string]$remaining[$index]
    if (($token -eq '--help') -or ($token -eq '-h')) {
        $Script:HelpRequested = $true
        $index++
    } elseif ($token -eq '--list') {
        $Script:ListOnly = $true
        $index++
    } elseif ($token -eq '--dry-run') {
        $Script:DryRun = $true
        $index++
    } elseif ($token -eq '--uninstall') {
        $Script:Uninstall = $true
        $index++
    } elseif ($token -eq '--force') {
        $Script:Force = $true
        $index++
    } elseif ($token -eq '--ref') {
        if (($index + 1) -ge $remaining.Count) {
            Exit-UsageError '--ref requires a value'
        }
        $Script:RefValue = [string]$remaining[$index + 1]
        $index += 2
    } elseif ($token.StartsWith('--ref=')) {
        $refArgValue = $token.Substring('--ref='.Length)
        if ($refArgValue -eq '') {
            Exit-UsageError '--ref requires a value'
        }
        $Script:RefValue = $refArgValue
        $index++
    } elseif ($token -eq '--repo') {
        if (($index + 1) -ge $remaining.Count) {
            Exit-UsageError '--repo requires a value'
        }
        $Script:RepoValue = [string]$remaining[$index + 1]
        $index += 2
    } elseif ($token.StartsWith('--repo=')) {
        $repoArgValue = $token.Substring('--repo='.Length)
        if ($repoArgValue -eq '') {
            Exit-UsageError '--repo requires a value'
        }
        $Script:RepoValue = $repoArgValue
        $index++
    } elseif ($token -eq '--source-dir') {
        if (($index + 1) -ge $remaining.Count) {
            Exit-UsageError '--source-dir requires a value'
        }
        $Script:SourceDirValue = [string]$remaining[$index + 1]
        $index += 2
    } elseif ($token.StartsWith('--source-dir=')) {
        $sourceDirArgValue = $token.Substring('--source-dir='.Length)
        if ($sourceDirArgValue -eq '') {
            Exit-UsageError '--source-dir requires a value'
        }
        $Script:SourceDirValue = $sourceDirArgValue
        $index++
    } elseif ($token -eq '--editor') {
        if (($index + 1) -ge $remaining.Count) {
            Exit-UsageError '--editor requires a value'
        }
        Add-EditorsCsv ([string]$remaining[$index + 1])
        $index += 2
    } elseif ($token.StartsWith('--editor=')) {
        $editorValue = $token.Substring('--editor='.Length)
        if ($editorValue -eq '') {
            Exit-UsageError '--editor requires a value'
        }
        Add-EditorsCsv $editorValue
        $index++
    } elseif ($token -eq '--') {
        $index++
        while ($index -lt $remaining.Count) {
            Add-EditorsCsv ([string]$remaining[$index])
            $index++
        }
    } elseif ($token.StartsWith('-')) {
        Exit-UsageError "unknown flag: $token"
    } else {
        Add-EditorsCsv $token
        $index++
    }
}

if ([bool]$Help -or ($Script:HelpRequested)) {
    Print-Usage
    exit 0
}

Resolve-Paths

if ($Script:ListOnly) {
    Print-List
    exit 0
}

if ($Script:EditorsSelected.Count -eq 0) {
    Exit-UsageError 'no editor specified (use --editor <name>, a positional <name>, or --editor all)'
}

Resolve-SourceDir

try {
    foreach ($editorName in $Script:EditorsSelected) {
        if ($Script:Uninstall) {
            Uninstall-Editor $editorName
        } else {
            Install-Editor $editorName
        }
    }
} finally {
    if (-not [string]::IsNullOrEmpty($Script:CloneDir)) {
        Remove-Item -LiteralPath $Script:CloneDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
