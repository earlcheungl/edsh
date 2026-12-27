#!/usr/bin/env bash
# Boot the isolated test profile with the DSH CLI on PATH. The plugin opens
# the Tauri window. Install @deepseek-ai/dsh first (or put dsh on PATH).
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
mkdir -p "$DSH_HOME/bin"
cp -f "$BIN" "$DSH_HOME/bin/dsh-lite-shell"

export GSETTINGS_BACKEND=memory
export XDG_DATA_HOME="$ROOT/.test-xdg/data"
export XDG_CACHE_HOME="$ROOT/.test-xdg/cache"
export XDG_CONFIG_HOME="$ROOT/.test-xdg/config"
export XDG_STATE_HOME="$ROOT/.test-xdg/state"
export TMPDIR="$ROOT/.test-xdg/tmp"
mkdir -p "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$TMPDIR"

# The sandboxed /run/user/<uid> is read-only, but tray-icon writes its PNG
# under $XDG_RUNTIME_DIR/tray-icon. Use a writable runtime dir and link the
# compositor's Wayland socket into it.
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

if ! command -v dsh >/dev/null 2>&1; then
  echo "dsh CLI not found on PATH; install @deepseek-ai/dsh before running the plugin test." >&2
  exit 1
fi

exec dsh web --port 0 --no-open
