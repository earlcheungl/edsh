#!/usr/bin/env bash
# Shell-first isolated test: start the native client directly (like the
# desktop icon does). It runs the command in DSH_LITE_COMMAND; set it to a
# working "dsh web --port 0 --no-open" command (or pass a custom command).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DSH_HOME="${DSH_HOME:-$ROOT/.test-home}"
export DSH_HOME
DSH_HOME="$DSH_HOME" "$ROOT/scripts/prepare-test-profile.sh"

BIN="${DSH_LITE_SHELL:-}"
if [ -z "$BIN" ]; then
  for candidate in "$ROOT/src-tauri/target/release/dsh-lite-shell" "$ROOT/src-tauri/target/debug/dsh-lite-shell"; do
    if [ -x "$candidate" ]; then
      BIN="$candidate"
      break
    fi
  done
fi
if [ -z "$BIN" ] || [ ! -x "$BIN" ]; then
  echo "shell binary not built: $BIN" >&2
  exit 1
fi

if [ -z "${DSH_LITE_COMMAND:-}" ]; then
  if ! command -v dsh >/dev/null 2>&1; then
    echo "DSH_LITE_COMMAND is unset and no 'dsh' CLI is on PATH." >&2
    echo "Install @deepseek-ai/dsh, or set DSH_LITE_COMMAND='dsh web --port 0 --no-open'." >&2
    exit 1
  fi
  DSH_LITE_COMMAND="dsh web --port 0 --no-open"
  export DSH_LITE_COMMAND
fi

export GSETTINGS_BACKEND=memory
export XDG_DATA_HOME="$ROOT/.test-xdg/data"
export XDG_CACHE_HOME="$ROOT/.test-xdg/cache"
export XDG_CONFIG_HOME="$ROOT/.test-xdg/config"
export XDG_STATE_HOME="$ROOT/.test-xdg/state"
export TMPDIR="$ROOT/.test-xdg/tmp"
mkdir -p "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$TMPDIR"

ORIG_RUNTIME="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export XDG_RUNTIME_DIR="$ROOT/.test-xdg/runtime"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
if [ -n "${WAYLAND_DISPLAY:-}" ] && [ -e "$ORIG_RUNTIME/$WAYLAND_DISPLAY" ]; then
  ln -sfn "$ORIG_RUNTIME/$WAYLAND_DISPLAY" "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
fi
if [ -e "$ORIG_RUNTIME/bus" ]; then
  ln -sfn "$ORIG_RUNTIME/bus" "$XDG_RUNTIME_DIR/bus"
fi

exec "$BIN"
