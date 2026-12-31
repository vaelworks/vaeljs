#!/usr/bin/env bash
# Install VaelJS editor integrations (Bash — Linux/macOS/WSL/Git Bash).
#
# Mirrors install.ps1, install.vts, and install.vsh: same CLI, same
# safety guarantees, same 14-editor coverage. Never assumes the current
# working directory: sources are resolved relative to this script.
set -euo pipefail

# BASH_SOURCE[0] is empty when piped via stdin (`curl ... | bash -s --`);
# fall back to the current directory then (local-checkout detection and
# remote-clone source resolution below handle the stdin case).
_script_source="${BASH_SOURCE[0]:-}"
if [ -n "$_script_source" ] && [ -f "$_script_source" ]; then
  SCRIPT_DIR=$(cd -- "$(dirname -- "$_script_source")" && pwd)
else
  SCRIPT_DIR="$PWD"
fi
SRC_DIR="$SCRIPT_DIR"

ALL_EDITORS="bat emacs fresh helix jetbrains nano neovim openidea ttt vi vim visual-studio vscode zed"

DRY_RUN=0
UNINSTALL=0
FORCE=0
LIST_ONLY=0
HELP=0
EDITORS_SELECTED=""
REF="${VAELJS_REF:-dev}"
REPO="${VAELJS_REPO:-https://github.com/vaelworks/vaeljs.git}"
SOURCE_DIR_OVERRIDE="${VAELJS_SOURCE_DIR:-}"
CLONE_DIR=""

# Temp files created during the run are removed on EXIT (including on
# error paths that exit via clobber_error/usage_error), so no temp-file
# leaks remain if an install step fails part-way through.
VAELJS_TMP_FILES=()
cleanup_tmp_files() {
  if [ -n "${CLONE_DIR:-}" ] && [ -d "$CLONE_DIR" ]; then
    rm -rf -- "$CLONE_DIR"
  fi
  if [ "${#VAELJS_TMP_FILES[@]}" -gt 0 ]; then
    for tmp_file in "${VAELJS_TMP_FILES[@]}"; do
      rm -f -- "$tmp_file"
    done
  fi
}
trap cleanup_tmp_files EXIT
register_tmp_file() {
  VAELJS_TMP_FILES+=("$1")
}

# Platform detection (Bash 3.2 compatible; no associative arrays).
UNAME_S=$(uname -s 2>/dev/null || printf '%s' unknown)
IS_WINDOWS=0
IS_MACOS=0
case "$UNAME_S" in
  Darwin) IS_MACOS=1 ;;
  MINGW*|MSYS*|CYGWIN*) IS_WINDOWS=1 ;;
esac
if [ "${OS:-}" = "Windows_NT" ]; then
  IS_WINDOWS=1
fi

# Resolved in resolve_paths() after --help handling.
HOME_DIR=""
CONFIG_DIR=""
DATA_DIR=""

resolve_paths() {
  if [ "$IS_WINDOWS" -eq 1 ]; then
    HOME_DIR="${USERPROFILE:-${HOME:-}}"
    if [ -z "${XDG_CONFIG_HOME:-}" ]; then
      CONFIG_DIR="${APPDATA:-$HOME_DIR/AppData/Roaming}"
    else
      CONFIG_DIR="$XDG_CONFIG_HOME"
    fi
    if [ -z "${XDG_DATA_HOME:-}" ]; then
      DATA_DIR="${LOCALAPPDATA:-$HOME_DIR/AppData/Local}"
    else
      DATA_DIR="$XDG_DATA_HOME"
    fi
  else
    HOME_DIR="${HOME:-${USERPROFILE:-}}"
    CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME_DIR/.config}"
    DATA_DIR="${XDG_DATA_HOME:-$HOME_DIR/.local/share}"
  fi
  if [ -z "$HOME_DIR" ]; then
    printf '%s\n' "error: cannot determine home directory (HOME/USERPROFILE unset)" >&2
    exit 2
  fi
}

print_usage() {
  cat <<'EOF'
Usage: install.sh [--editor <name[,name...]>] [<name>...] [options]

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
  ./editors/install.sh --editor all
  ./editors/install.sh --editor nano,vi --editor helix
  ./editors/install.sh nano vim
  ./editors/install.sh --list
  ./editors/install.sh --dry-run --editor all
  ./editors/install.sh --uninstall --editor nano
  curl -fsSL https://raw.githubusercontent.com/vaelworks/vaeljs/dev/editors/install.sh | bash -s -- --editor all
EOF
}

usage_error() {
  printf '%s\n' "error: $1" >&2
  print_usage >&2
  exit 2
}

is_editors_dir() {
  [ -f "$1/nano/vaeljs.nanorc" ]
}

# Resolve SRC_DIR for an install run. --source-dir/VAELJS_SOURCE_DIR
# wins; otherwise a local checkout next to this script (or in the
# current directory, for piped runs) is used directly with zero
# network. When piped remotely with no local sources, shallow-clone
# $REPO at $REF into a temp directory (removed on EXIT by the trap
# above) and init only the submodules for the selected editors.
# --help/--list/--uninstall never clone: uninstall needs no sources.
resolve_source_dir() {
  if [ "$HELP" -eq 1 ] || [ "$LIST_ONLY" -eq 1 ] || [ "$UNINSTALL" -eq 1 ]; then
    return 0
  fi
  if [ -n "$SOURCE_DIR_OVERRIDE" ]; then
    if is_editors_dir "$SOURCE_DIR_OVERRIDE"; then
      SRC_DIR="$SOURCE_DIR_OVERRIDE"
      return 0
    fi
    if is_editors_dir "$SOURCE_DIR_OVERRIDE/editors"; then
      SRC_DIR="$SOURCE_DIR_OVERRIDE/editors"
      return 0
    fi
    usage_error "--source-dir '$SOURCE_DIR_OVERRIDE' is not an editors directory (expected nano/vaeljs.nanorc under it or under $SOURCE_DIR_OVERRIDE/editors)"
  fi
  if is_editors_dir "$SCRIPT_DIR"; then
    SRC_DIR="$SCRIPT_DIR"
    return 0
  fi
  if is_editors_dir "$SCRIPT_DIR/editors"; then
    SRC_DIR="$SCRIPT_DIR/editors"
    return 0
  fi
  if is_editors_dir "$PWD"; then
    SRC_DIR="$PWD"
    return 0
  fi
  if is_editors_dir "$PWD/editors"; then
    SRC_DIR="$PWD/editors"
    return 0
  fi
  if ! command -v git >/dev/null 2>&1; then
    printf '%s\n' "error: git is required to install from a remote script (or pass --source-dir <dir>)" >&2
    exit 1
  fi
  CLONE_DIR=$(mktemp -d "${TMPDIR:-/tmp}/vaeljs-editors.XXXXXX")
  repo_dir="$CLONE_DIR/repo"
  printf '%s\n' "cloning $REPO at $REF ..."
  if ! git clone --depth 1 --branch "$REF" "$REPO" "$repo_dir"; then
    printf '%s\n' "error: failed to clone $REPO at $REF" >&2
    exit 1
  fi
  for editor_name in $EDITORS_SELECTED; do
    case "$editor_name" in
      neovim|zed|fresh|vscode|visual-studio|helix|ttt)
        if ! git -C "$repo_dir" submodule update --init --depth 1 "editors/$editor_name"; then
          printf '%s\n' "error: failed to init submodule editors/$editor_name" >&2
          exit 1
        fi
        ;;
    esac
  done
  SRC_DIR="$repo_dir/editors"
  if ! is_editors_dir "$SRC_DIR"; then
    printf '%s\n' "error: cloned repository does not contain editors/nano/vaeljs.nanorc: $SRC_DIR" >&2
    exit 1
  fi
}

is_supported_editor() {
  case " $ALL_EDITORS " in
    *" $1 "*) return 0 ;;
    *) return 1 ;;
  esac
}

add_editor() {
  name="$1"
  case " $EDITORS_SELECTED " in
    *" $name "*) ;;
    *)
      if [ -z "$EDITORS_SELECTED" ]; then
        EDITORS_SELECTED="$name"
      else
        EDITORS_SELECTED="$EDITORS_SELECTED $name"
      fi
      ;;
  esac
}

add_editors_csv() {
  csv="$1"
  if [ -z "$csv" ]; then
    usage_error "empty editor name in: $csv"
  fi
  # Reject leading/trailing/doubled commas up front: IFS splitting drops
  # a trailing empty field, so `nano,` must be caught here.
  case "$csv" in
    ','*|*','|*',,'*) usage_error "empty editor name in: $csv" ;;
  esac
  old_ifs="$IFS"
  had_noglob=0
  case "$-" in *f*) had_noglob=1 ;; esac
  # Disable globbing so a token like `*` is treated as a (unknown) editor
  # name instead of expanding to filenames in the current directory.
  set -f
  IFS=','
  # Word splitting on commas is intended here.
  # shellcheck disable=SC2086
  set -- $csv
  IFS="$old_ifs"
  if [ "$had_noglob" -eq 0 ]; then
    set +f
  fi
  for token in "$@"; do
    token=$(printf '%s' "$token" | tr -d ' \t\r\n' | tr '[:upper:]' '[:lower:]')
    if [ -z "$token" ]; then
      usage_error "empty editor name in: $csv"
    fi
    if [ "$token" = "all" ]; then
      for name in $ALL_EDITORS; do
        add_editor "$name"
      done
    elif is_supported_editor "$token"; then
      add_editor "$token"
    else
      usage_error "unknown editor: $token (supported: $ALL_EDITORS all)"
    fi
  done
}

# --- Target path helpers -------------------------------------------------

bat_config_dir() {
  printf '%s\n' "${BAT_CONFIG_DIR:-$CONFIG_DIR/bat}"
}

neovim_target() {
  if [ "$IS_WINDOWS" -eq 1 ]; then
    printf '%s\n' "$DATA_DIR/nvim-data/site/pack/vaeljs/start/vaeljs.nvim"
  else
    printf '%s\n' "$DATA_DIR/nvim/site/pack/vaeljs/start/vaeljs.nvim"
  fi
}

vim_target() {
  if [ "$IS_WINDOWS" -eq 1 ]; then
    printf '%s\n' "$HOME_DIR/vimfiles/pack/vaeljs/start/vaeljs-vim"
  else
    printf '%s\n' "$HOME_DIR/.vim/pack/vaeljs/start/vaeljs-vim"
  fi
}

visual_studio_target() {
  printf '%s\n' "$HOME_DIR/.vs/Extensions/vaeljs"
}

zed_target() {
  if [ "$IS_WINDOWS" -eq 1 ]; then
    printf '%s\n' "$DATA_DIR/Zed/extensions/dev/vaeljs"
  elif [ "$IS_MACOS" -eq 1 ] && [ -z "${XDG_DATA_HOME:-}" ]; then
    printf '%s\n' "$HOME_DIR/Library/Application Support/Zed/extensions/dev/vaeljs"
  else
    printf '%s\n' "$DATA_DIR/zed/extensions/dev/vaeljs"
  fi
}

editor_target_path() {
  case "$1" in
    bat) printf '%s\n' "$(bat_config_dir)/syntaxes/VaelJS.sublime-syntax" ;;
    emacs) printf '%s\n' "$CONFIG_DIR/emacs/site-lisp/vaeljs-mode.el" ;;
    fresh) printf '%s\n' "$CONFIG_DIR/fresh/packages/vaeljs-fresh" ;;
    helix) printf '%s\n' "$CONFIG_DIR/helix/languages.toml" ;;
    jetbrains) printf '%s\n' "$CONFIG_DIR/vaeljs-textmate-bundle" ;;
    nano) printf '%s (syntax: %s)\n' "$HOME_DIR/.nanorc" "$HOME_DIR/.nano/vaeljs.nanorc" ;;
    neovim) neovim_target ;;
    openidea) printf '%s\n' "$CONFIG_DIR/openidea/vaeljs" ;;
    ttt) printf '%s\n' "$CONFIG_DIR/ttt/plugins/ttt-vaeljs" ;;
    vi) printf '%s\n' "$HOME_DIR/.exrc" ;;
    vim) vim_target ;;
    visual-studio) visual_studio_target ;;
    vscode) printf '%s\n' "$SRC_DIR/vscode (via: code --install-extension vaelworks.vaeljs)" ;;
    zed) zed_target ;;
    *) printf '%s\n' "" ;;
  esac
}

print_list() {
  for name in $ALL_EDITORS; do
    printf '%s: %s\n' "$name" "$(editor_target_path "$name")"
  done
}

# --- Logging / filesystem helpers ----------------------------------------

log_line() {
  printf '%s\n' "$*"
}

dry_log() {
  printf '%s\n' "[dry-run] $*"
}

ensure_parent_dir() {
  dir_path=$(dirname -- "$1")
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "mkdir -p $dir_path"
  else
    mkdir -p -- "$dir_path"
  fi
}

# Refuse to clobber, with a clear message, unless --force was given.
clobber_error() {
  printf '%s\n' "error: $1" >&2
  printf '%s\n' "error: refusing to overwrite it; pass --force to overwrite" >&2
  exit 1
}

# copy_file <src> <dest> [managed]
# A managed copy (inside a .vaeljs-managed dir) may overwrite freely; a
# standalone copy must be identical or --force must be set.
copy_file() {
  src="$1"
  dest="$2"
  managed="${3:-}"
  if [ ! -f "$src" ]; then
    printf '%s\n' "error: source not found: $src" >&2
    exit 1
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "copy $src -> $dest"
    return 0
  fi
  if [ -L "$dest" ]; then
    # Never follow a symlink when writing: replace the link itself.
    rm -f -- "$dest"
  elif [ -d "$dest" ]; then
    if [ "$FORCE" -eq 1 ]; then
      rm -rf -- "$dest"
    else
      clobber_error "target is a directory: $dest"
    fi
  elif [ -f "$dest" ] && [ -z "$managed" ] && [ "$FORCE" -ne 1 ]; then
    if cmp -s -- "$src" "$dest"; then
      log_line "already up to date: $dest"
      return 0
    fi
    clobber_error "target exists with different content: $dest"
  fi
  ensure_parent_dir "$dest"
  cp -- "$src" "$dest"
  log_line "copy $src -> $dest"
}

# copy_tree <src-dir> <dest-dir> — recursive, never copies .git.
copy_tree() {
  src="$1"
  dest="$2"
  if [ ! -d "$src" ]; then
    printf '%s\n' "error: source directory not found: $src" >&2
    exit 1
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "copy directory $src -> $dest (excluding .git)"
    return 0
  fi
  mkdir -p -- "$dest"
  list_file=$(mktemp "${TMPDIR:-/tmp}/vaeljs-copy-list.XXXXXX")
  register_tmp_file "$list_file"
  (cd -- "$src" && find . -name '.git' -prune -o -print) > "$list_file"
  while IFS= read -r rel || [ -n "$rel" ]; do
    rel=${rel#./}
    if [ -z "$rel" ] || [ "$rel" = "." ]; then
      continue
    fi
    src_path="$src/$rel"
    dest_path="$dest/$rel"
    if [ -L "$src_path" ]; then
      ensure_parent_dir "$dest_path"
      if [ -e "$dest_path" ] || [ -L "$dest_path" ]; then
        rm -rf -- "$dest_path"
      fi
      link_target=$(readlink "$src_path")
      ln -s -- "$link_target" "$dest_path"
    elif [ -d "$src_path" ]; then
      mkdir -p -- "$dest_path"
    elif [ -f "$src_path" ]; then
      ensure_parent_dir "$dest_path"
      if [ -L "$dest_path" ]; then
        rm -f -- "$dest_path"
      fi
      cp -- "$src_path" "$dest_path"
    fi
  done < "$list_file"
  rm -f -- "$list_file"
  log_line "copy directory $src -> $dest"
}

check_managed_dir() {
  target="$1"
  if [ "$DRY_RUN" -eq 1 ]; then
    return 0
  fi
  if [ -L "$target" ]; then
    if [ "$FORCE" -eq 1 ]; then
      rm -f -- "$target"
      return 0
    fi
    clobber_error "target is a symlink: $target"
  fi
  if [ -e "$target" ] && [ ! -d "$target" ]; then
    if [ "$FORCE" -eq 1 ]; then
      rm -f -- "$target"
      return 0
    fi
    clobber_error "target exists and is not a directory: $target"
  fi
  if [ -d "$target" ] && [ ! -f "$target/.vaeljs-managed" ] && [ "$FORCE" -ne 1 ]; then
    if [ -n "$(ls -A -- "$target" 2>/dev/null)" ]; then
      clobber_error "target directory exists and is not managed by vaeljs (no .vaeljs-managed marker): $target"
    fi
  fi
}

write_marker() {
  target="$1"
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "write marker $target/.vaeljs-managed"
    return 0
  fi
  mkdir -p -- "$target"
  printf '%s\n' "managed by vaeljs editor installers" > "$target/.vaeljs-managed"
}

remove_file_target() {
  target="$1"
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "remove file $target"
    return 0
  fi
  if [ -L "$target" ] || [ -f "$target" ]; then
    rm -f -- "$target"
    log_line "removed: $target"
  elif [ -d "$target" ]; then
    printf '%s\n' "skip: $target is a directory (not removing)" >&2
  else
    log_line "not installed: $target"
  fi
}

remove_managed_dir() {
  editor_name="$1"
  target="$2"
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "remove directory $target"
    return 0
  fi
  if [ -L "$target" ]; then
    rm -f -- "$target"
    log_line "removed: $target"
    return 0
  fi
  if [ ! -e "$target" ]; then
    log_line "not installed: $target"
    return 0
  fi
  if [ ! -d "$target" ]; then
    if [ "$FORCE" -eq 1 ]; then
      rm -f -- "$target"
      log_line "removed: $target"
    else
      printf '%s\n' "skip: $editor_name ($target is not a managed directory; pass --force to remove)" >&2
    fi
    return 0
  fi
  if [ "$target" = "$HOME_DIR" ] || [ "$target" = "/" ] || [ -z "$target" ]; then
    printf '%s\n' "error: refusing to remove unsafe path: $target" >&2
    exit 1
  fi
  if [ ! -f "$target/.vaeljs-managed" ] && [ "$FORCE" -ne 1 ]; then
    printf '%s\n' "skip: $editor_name ($target has no .vaeljs-managed marker; pass --force to remove)" >&2
    return 0
  fi
  rm -rf -- "$target"
  log_line "removed: $target"
}

# --- Managed config blocks ------------------------------------------------
# install_managed_block <file> <start-marker> <end-marker> <body-file>
# Replaces the block in place if the markers exist, otherwise appends it
# (with a blank-line separator). User lines outside the block are kept,
# so running this twice yields a byte-identical file with one block.
install_managed_block() {
  file="$1"
  start_marker="$2"
  end_marker="$3"
  body_file="$4"
  if [ ! -f "$body_file" ]; then
    printf '%s\n' "error: source not found: $body_file" >&2
    exit 1
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "update managed block in $file (from $body_file)"
    return 0
  fi
  ensure_parent_dir "$file"
  dir_path=$(dirname -- "$file")
  tmp_file=$(mktemp "$dir_path/.vaeljs-block.XXXXXX")
  register_tmp_file "$tmp_file"

  # Only read the file when it is a regular file ([ -f ] is false for a
  # dangling symlink, which must never be cat'ed/grep'ed). A dangling
  # symlink is unlinked below before the new file is moved into place.
  has_start=0
  has_end=0
  start_line=""
  end_line=""
  if [ -f "$file" ]; then
    start_line=$(awk -v m="$start_marker" '$0 == m { print NR; exit }' "$file")
    end_line=$(awk -v m="$end_marker" '$0 == m { print NR; exit }' "$file")
    if [ -n "$start_line" ]; then has_start=1; fi
    if [ -n "$end_line" ]; then has_end=1; fi
  fi
  # A valid block needs the end marker strictly after the start marker.
  valid_block=0
  if [ -n "$start_line" ] && [ -n "$end_line" ] && [ "$end_line" -gt "$start_line" ]; then
    valid_block=1
  fi

  if [ "$valid_block" -eq 1 ]; then
    awk -v start="$start_marker" -v endm="$end_marker" -v body="$body_file" '
      BEGIN { inblock = 0; done = 0 }
      $0 == start {
        if (!done) {
          print start
          while ((getline bl < body) > 0) print bl
          close(body)
          print endm
          done = 1
        }
        inblock = 1
        next
      }
      inblock && $0 == endm { inblock = 0; next }
      inblock { next }
      { print }
    ' "$file" > "$tmp_file"
  elif [ "$has_start" -eq 0 ] && [ "$has_end" -eq 0 ]; then
    if [ -f "$file" ]; then
      cat -- "$file" > "$tmp_file"
      if [ -s "$file" ] && [ -n "$(tail -c 1 "$file")" ]; then
        printf '\n' >> "$tmp_file"
      fi
      if [ -s "$file" ]; then
        printf '\n' >> "$tmp_file"
      fi
    fi
    printf '%s\n' "$start_marker" >> "$tmp_file"
    cat -- "$body_file" >> "$tmp_file"
    if [ -s "$body_file" ] && [ -n "$(tail -c 1 "$body_file")" ]; then
      printf '\n' >> "$tmp_file"
    fi
    printf '%s\n' "$end_marker" >> "$tmp_file"
  else
    if [ "$FORCE" -ne 1 ]; then
      rm -f -- "$tmp_file"
      clobber_error "managed block markers in $file are incomplete (found only one of start/end markers)"
    fi
    # --force: remove ONLY the orphaned/dangling marker line(s), never
    # user lines: an end-only marker loses just that end line (every line
    # before and after it is preserved), and a dangling start marker
    # loses just that start line. Then append a fresh block.
    skip_start=0
    skip_end=0
    if [ -n "$start_line" ]; then
      skip_start="$start_line"
    fi
    if [ -n "$end_line" ]; then
      if [ -z "$start_line" ] || [ "$end_line" -lt "$start_line" ]; then
        skip_end="$end_line"
      fi
    fi
    awk -v sline="$skip_start" -v eline="$skip_end" '
      NR == sline || NR == eline { next }
      { print }
    ' "$file" > "$tmp_file"
    if [ -s "$tmp_file" ] && [ -n "$(tail -c 1 "$tmp_file")" ]; then
      printf '\n' >> "$tmp_file"
    fi
    if [ -s "$tmp_file" ]; then
      printf '\n' >> "$tmp_file"
    fi
    printf '%s\n' "$start_marker" >> "$tmp_file"
    cat -- "$body_file" >> "$tmp_file"
    if [ -s "$body_file" ] && [ -n "$(tail -c 1 "$body_file")" ]; then
      printf '\n' >> "$tmp_file"
    fi
    printf '%s\n' "$end_marker" >> "$tmp_file"
  fi

  if [ -L "$file" ]; then
    rm -f -- "$file"
  fi
  mv -- "$tmp_file" "$file"
  log_line "update managed block in $file"
}

# remove_managed_block <file> <start-marker> <end-marker>
# Removes the block (and the blank-line separator before it); user lines
# are preserved. Deletes the file if nothing but whitespace remains.
remove_managed_block() {
  file="$1"
  start_marker="$2"
  end_marker="$3"
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "remove managed block from $file"
    return 0
  fi
  if [ ! -f "$file" ] && [ ! -L "$file" ]; then
    log_line "not installed: $file"
    return 0
  fi
  # Dangling symlink: [ -f ] is false, so never read/cat it; unlink the
  # link itself instead of crashing.
  if [ -L "$file" ] && [ ! -f "$file" ]; then
    rm -f -- "$file"
    log_line "not installed: $file"
    return 0
  fi
  if ! grep -qxF -- "$start_marker" "$file" 2>/dev/null; then
    log_line "no managed block in $file"
    return 0
  fi
  # Validate ordering: the end marker must come strictly after the start.
  start_line=$(awk -v m="$start_marker" '$0 == m { print NR; exit }' "$file")
  end_line=$(awk -v m="$end_marker" -v s="$start_line" 'NR > s && $0 == m { print NR; exit }' "$file")
  if [ -z "$end_line" ]; then
    if [ "$FORCE" -ne 1 ]; then
      printf '%s\n' "error: managed block in $file has a start marker with no matching end marker after it; refusing to remove it; pass --force to remove only the dangling start marker" >&2
      exit 1
    fi
    # --force: remove ONLY the dangling start-marker line; never delete
    # user lines after it (to EOF).
    ensure_parent_dir "$file"
    dir_path=$(dirname -- "$file")
    tmp_file=$(mktemp "$dir_path/.vaeljs-block.XXXXXX")
    register_tmp_file "$tmp_file"
    awk -v sline="$start_line" 'NR != sline { print }' "$file" > "$tmp_file"
    if awk 'NF { found = 1 } END { exit(found ? 0 : 1) }' "$tmp_file"; then
      if [ -L "$file" ]; then
        rm -f -- "$file"
      fi
      mv -- "$tmp_file" "$file"
    else
      rm -f -- "$tmp_file"
      rm -f -- "$file"
    fi
    log_line "remove managed block from $file"
    return 0
  fi
  ensure_parent_dir "$file"
  dir_path=$(dirname -- "$file")
  tmp_file=$(mktemp "$dir_path/.vaeljs-block.XXXXXX")
  register_tmp_file "$tmp_file"
  awk -v start="$start_marker" -v endm="$end_marker" '
    BEGIN { inblock = 0; pending_blank = 0 }
    {
      if (inblock) {
        if ($0 == endm) inblock = 0
        next
      }
      if ($0 == start) { inblock = 1; pending_blank = 0; next }
      if (pending_blank) { print ""; pending_blank = 0 }
      if ($0 == "") { pending_blank = 1; next }
      print
    }
    END { if (pending_blank) print "" }
  ' "$file" > "$tmp_file"

  if awk 'NF { found = 1 } END { exit(found ? 0 : 1) }' "$tmp_file"; then
    if [ -L "$file" ]; then
      rm -f -- "$file"
    fi
    mv -- "$tmp_file" "$file"
  else
    rm -f -- "$tmp_file"
    rm -f -- "$file"
  fi
  log_line "remove managed block from $file"
}

rebuild_bat_cache() {
  cfg_dir=$(bat_config_dir)
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "BAT_CONFIG_DIR=$cfg_dir bat cache --build"
    return 0
  fi
  if command -v bat >/dev/null 2>&1; then
    BAT_CONFIG_DIR="$cfg_dir" bat cache --build >/dev/null 2>&1 || true
    log_line "bat cache --build (BAT_CONFIG_DIR=$cfg_dir)"
  fi
}

# --- Per-editor install/uninstall -----------------------------------------

install_bat() {
  copy_file "$SRC_DIR/bat/VaelJS.sublime-syntax" "$(bat_config_dir)/syntaxes/VaelJS.sublime-syntax"
  rebuild_bat_cache
}
uninstall_bat() {
  remove_file_target "$(bat_config_dir)/syntaxes/VaelJS.sublime-syntax"
  rebuild_bat_cache
}

install_emacs() {
  copy_file "$SRC_DIR/emacs/vaeljs-mode.el" "$CONFIG_DIR/emacs/site-lisp/vaeljs-mode.el"
}
uninstall_emacs() {
  remove_file_target "$CONFIG_DIR/emacs/site-lisp/vaeljs-mode.el"
}

install_fresh() {
  target="$CONFIG_DIR/fresh/packages/vaeljs-fresh"
  check_managed_dir "$target"
  copy_file "$SRC_DIR/fresh/package.json" "$target/package.json" managed
  copy_tree "$SRC_DIR/fresh/grammars" "$target/grammars"
  write_marker "$target"
}
uninstall_fresh() {
  remove_managed_dir fresh "$CONFIG_DIR/fresh/packages/vaeljs-fresh"
}

install_helix() {
  install_managed_block "$CONFIG_DIR/helix/languages.toml" "# >>> vaeljs >>>" "# <<< vaeljs <<<" "$SRC_DIR/helix/languages.toml"
}
uninstall_helix() {
  remove_managed_block "$CONFIG_DIR/helix/languages.toml" "# >>> vaeljs >>>" "# <<< vaeljs <<<"
}

install_jetbrains() {
  target="$CONFIG_DIR/vaeljs-textmate-bundle"
  check_managed_dir "$target"
  copy_file "$SRC_DIR/jetbrains/package.json" "$target/package.json" managed
  copy_file "$SRC_DIR/jetbrains/syntaxes/vaeljs.tmLanguage.json" "$target/syntaxes/vaeljs.tmLanguage.json" managed
  write_marker "$target"
}
uninstall_jetbrains() {
  remove_managed_dir jetbrains "$CONFIG_DIR/vaeljs-textmate-bundle"
}

install_nano() {
  copy_file "$SRC_DIR/nano/vaeljs.nanorc" "$HOME_DIR/.nano/vaeljs.nanorc"
  if [ "$DRY_RUN" -eq 1 ]; then
    # Inline body, not a temp file: print a clean description.
    dry_log "update managed block in $HOME_DIR/.nanorc (from nano include)"
    return 0
  fi
  body_file=$(mktemp "${TMPDIR:-/tmp}/vaeljs-nano-body.XXXXXX")
  register_tmp_file "$body_file"
  printf '%s\n' 'include "~/.nano/vaeljs.nanorc"' > "$body_file"
  install_managed_block "$HOME_DIR/.nanorc" "# >>> vaeljs >>>" "# <<< vaeljs <<<" "$body_file"
  rm -f -- "$body_file"
}
uninstall_nano() {
  remove_file_target "$HOME_DIR/.nano/vaeljs.nanorc"
  remove_managed_block "$HOME_DIR/.nanorc" "# >>> vaeljs >>>" "# <<< vaeljs <<<"
}

install_neovim() {
  target=$(neovim_target)
  check_managed_dir "$target"
  for sub in after ftdetect lua plugin syntax; do
    if [ -d "$SRC_DIR/neovim/$sub" ]; then
      copy_tree "$SRC_DIR/neovim/$sub" "$target/$sub"
    fi
  done
  write_marker "$target"
}
uninstall_neovim() {
  remove_managed_dir neovim "$(neovim_target)"
}

install_openidea() {
  target="$CONFIG_DIR/openidea/vaeljs"
  check_managed_dir "$target"
  copy_file "$SRC_DIR/openidea/vaeljs.toml" "$target/vaeljs.toml" managed
  copy_file "$SRC_DIR/openidea/vaeljs-js.toml" "$target/vaeljs-js.toml" managed
  copy_file "$SRC_DIR/openidea/syntaxes/vaeljs.tmLanguage.json" "$target/syntaxes/vaeljs.tmLanguage.json" managed
  write_marker "$target"
}
uninstall_openidea() {
  remove_managed_dir openidea "$CONFIG_DIR/openidea/vaeljs"
}

install_ttt() {
  target="$CONFIG_DIR/ttt/plugins/ttt-vaeljs"
  check_managed_dir "$target"
  copy_file "$SRC_DIR/ttt/plugin.ttt.json" "$target/plugin.ttt.json" managed
  copy_file "$SRC_DIR/ttt/init.lua" "$target/init.lua" managed
  copy_file "$SRC_DIR/ttt/vaeljs.tmLanguage.json" "$target/vaeljs.tmLanguage.json" managed
  write_marker "$target"
  # Keep the grammar available even before the plugin is approved: the
  # plugin copies the identical file here itself on approval.
  copy_file "$SRC_DIR/ttt/vaeljs.tmLanguage.json" "$CONFIG_DIR/ttt/grammars/vaeljs.tmLanguage.json"
}
uninstall_ttt() {
  remove_managed_dir ttt "$CONFIG_DIR/ttt/plugins/ttt-vaeljs"
  remove_file_target "$CONFIG_DIR/ttt/grammars/vaeljs.tmLanguage.json"
}

install_vi() {
  install_managed_block "$HOME_DIR/.exrc" '" # >>> vaeljs >>>' '" # <<< vaeljs <<<' "$SRC_DIR/vi/vaeljs.exrc"
}
uninstall_vi() {
  remove_managed_block "$HOME_DIR/.exrc" '" # >>> vaeljs >>>' '" # <<< vaeljs <<<'
}

install_vim() {
  target=$(vim_target)
  check_managed_dir "$target"
  copy_file "$SRC_DIR/vim/ftdetect/vaeljs.vim" "$target/ftdetect/vaeljs.vim" managed
  copy_file "$SRC_DIR/vim/syntax/vaeljs.vim" "$target/syntax/vaeljs.vim" managed
  write_marker "$target"
}
uninstall_vim() {
  remove_managed_dir vim "$(vim_target)"
}

install_visual_studio() {
  if [ "$IS_WINDOWS" -ne 1 ]; then
    log_line "skip: visual-studio (Windows only)"
    return 0
  fi
  target=$(visual_studio_target)
  check_managed_dir "$target"
  copy_file "$SRC_DIR/visual-studio/Grammars/vaeljs.tmLanguage.json" "$target/Grammars/vaeljs.tmLanguage.json" managed
  copy_file "$SRC_DIR/visual-studio/Grammars/language-configuration.json" "$target/Grammars/language-configuration.json" managed
  write_marker "$target"
}
uninstall_visual_studio() {
  if [ "$IS_WINDOWS" -ne 1 ]; then
    log_line "skip: visual-studio (Windows only)"
    return 0
  fi
  remove_managed_dir visual-studio "$(visual_studio_target)"
}

install_vscode() {
  if ! command -v pnpm >/dev/null 2>&1 || ! command -v code >/dev/null 2>&1 || [ ! -f "$SRC_DIR/vscode/package.json" ]; then
    log_line "skip: vscode (requires pnpm and code on PATH)"
    return 0
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "cd $SRC_DIR/vscode && pnpm install && pnpm package"
    dry_log "code --install-extension <vsix>$([ "$FORCE" -eq 1 ] && printf '%s' ' --force')"
    return 0
  fi
  (cd -- "$SRC_DIR/vscode" && pnpm install && pnpm package)
  vsix=$(ls -t -- "$SRC_DIR"/vscode/*.vsix 2>/dev/null | head -n 1 || true)
  if [ -z "$vsix" ] || [ ! -f "$vsix" ]; then
    printf '%s\n' "error: vscode package produced no .vsix in $SRC_DIR/vscode" >&2
    exit 1
  fi
  if [ "$FORCE" -eq 1 ]; then
    code --install-extension "$vsix" --force
  else
    code --install-extension "$vsix"
  fi
  log_line "copy $SRC_DIR/vscode -> vscode extension vaelworks.vaeljs ($vsix)"
}
uninstall_vscode() {
  if ! command -v code >/dev/null 2>&1; then
    log_line "skip: vscode (requires code on PATH)"
    return 0
  fi
  if [ "$DRY_RUN" -eq 1 ]; then
    dry_log "code --uninstall-extension vaelworks.vaeljs"
    return 0
  fi
  code --uninstall-extension vaelworks.vaeljs || true
  log_line "removed: vscode extension vaelworks.vaeljs"
}

install_zed() {
  target=$(zed_target)
  check_managed_dir "$target"
  copy_file "$SRC_DIR/zed/extension.toml" "$target/extension.toml" managed
  copy_tree "$SRC_DIR/zed/languages" "$target/languages"
  write_marker "$target"
}
uninstall_zed() {
  remove_managed_dir zed "$(zed_target)"
}

install_editor() {
  case "$1" in
    bat) install_bat ;;
    emacs) install_emacs ;;
    fresh) install_fresh ;;
    helix) install_helix ;;
    jetbrains) install_jetbrains ;;
    nano) install_nano ;;
    neovim) install_neovim ;;
    openidea) install_openidea ;;
    ttt) install_ttt ;;
    vi) install_vi ;;
    vim) install_vim ;;
    visual-studio) install_visual_studio ;;
    vscode) install_vscode ;;
    zed) install_zed ;;
    *) usage_error "unknown editor: $1" ;;
  esac
}

uninstall_editor() {
  case "$1" in
    bat) uninstall_bat ;;
    emacs) uninstall_emacs ;;
    fresh) uninstall_fresh ;;
    helix) uninstall_helix ;;
    jetbrains) uninstall_jetbrains ;;
    nano) uninstall_nano ;;
    neovim) uninstall_neovim ;;
    openidea) uninstall_openidea ;;
    ttt) uninstall_ttt ;;
    vi) uninstall_vi ;;
    vim) uninstall_vim ;;
    visual-studio) uninstall_visual_studio ;;
    vscode) uninstall_vscode ;;
    zed) uninstall_zed ;;
    *) usage_error "unknown editor: $1" ;;
  esac
}

# --- Argument parsing ------------------------------------------------------

while [ $# -gt 0 ]; do
  case "$1" in
    --help|-h)
      HELP=1
      shift
      ;;
    --list)
      LIST_ONLY=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    --force)
      FORCE=1
      shift
      ;;
    --ref)
      if [ $# -lt 2 ]; then
        usage_error "--ref requires a value"
      fi
      REF="$2"
      shift 2
      ;;
    --ref=*)
      REF="${1#--ref=}"
      if [ -z "$REF" ]; then
        usage_error "--ref requires a value"
      fi
      shift
      ;;
    --repo)
      if [ $# -lt 2 ]; then
        usage_error "--repo requires a value"
      fi
      REPO="$2"
      shift 2
      ;;
    --repo=*)
      REPO="${1#--repo=}"
      if [ -z "$REPO" ]; then
        usage_error "--repo requires a value"
      fi
      shift
      ;;
    --source-dir)
      if [ $# -lt 2 ]; then
        usage_error "--source-dir requires a value"
      fi
      SOURCE_DIR_OVERRIDE="$2"
      shift 2
      ;;
    --source-dir=*)
      SOURCE_DIR_OVERRIDE="${1#--source-dir=}"
      if [ -z "$SOURCE_DIR_OVERRIDE" ]; then
        usage_error "--source-dir requires a value"
      fi
      shift
      ;;
    --editor)
      if [ $# -lt 2 ]; then
        usage_error "--editor requires a value"
      fi
      add_editors_csv "$2"
      shift 2
      ;;
    --editor=*)
      editor_value=${1#--editor=}
      if [ -z "$editor_value" ]; then
        usage_error "--editor requires a value"
      fi
      add_editors_csv "$editor_value"
      shift
      ;;
    --)
      shift
      while [ $# -gt 0 ]; do
        add_editors_csv "$1"
        shift
      done
      ;;
    -*)
      usage_error "unknown flag: $1"
      ;;
    *)
      add_editors_csv "$1"
      shift
      ;;
  esac
done

if [ "$HELP" -eq 1 ]; then
  print_usage
  exit 0
fi

resolve_paths

if [ "$LIST_ONLY" -eq 1 ]; then
  print_list
  exit 0
fi

if [ -z "$EDITORS_SELECTED" ]; then
  usage_error "no editor specified (use --editor <name>, a positional <name>, or --editor all)"
fi

resolve_source_dir

for editor_name in $EDITORS_SELECTED; do
  if [ "$UNINSTALL" -eq 1 ]; then
    uninstall_editor "$editor_name"
  else
    install_editor "$editor_name"
  fi
done
