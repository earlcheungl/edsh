#!/usr/bin/env bash
# Install the dsh-lite-shell plugin + native client into the *web* profile of a
# DSH home. Never touches the reserved `desktop` profile.
#
# Usage:
#   ./scripts/install.sh                 # uses DSH_HOME or ~/.dsh
#   DSH_HOME=/path/to/home ./scripts/install.sh --bin /path/to/dsh-lite-shell
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DSH_HOME="${DSH_HOME:-$HOME/.dsh}"
BIN="${DSH_LITE_BIN:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --bin)
      BIN="${2:?--bin needs a path}"
      shift 2
      ;;
    --dsh-home)
      DSH_HOME="${2:?--dsh-home needs a path}"
      shift 2
      ;;
    -h|--help)
      sed -n '2,8p' "$0"
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if [ -z "$BIN" ]; then
  for candidate in "$ROOT/src-tauri/target/release/dsh-lite-shell" "$ROOT/src-tauri/target/debug/dsh-lite-shell"; do
    if [ -x "$candidate" ]; then
      BIN="$candidate"
      break
    fi
  done
fi
if [ -z "$BIN" ] || [ ! -x "$BIN" ]; then
  echo "dsh-lite-shell binary not found; build it (cd src-tauri && cargo build --release) or pass --bin" >&2
  exit 1
fi

PROFILE="$DSH_HOME/profiles/web"
mkdir -p "$PROFILE/packages" "$PROFILE/node_modules" "$DSH_HOME/bin"

rm -rf "$PROFILE/packages/dsh-lite-shell"
cp -R "$ROOT/plugin" "$PROFILE/packages/dsh-lite-shell"
ln -sfn ../packages/dsh-lite-shell "$PROFILE/node_modules/dsh-lite-shell"

python3 - "$PROFILE/package.json" <<'PY'
import json, os, shutil, sys, time

path = sys.argv[1]
if os.path.exists(path):
    shutil.copy2(path, path + ".bak-" + time.strftime("%Y%m%d%H%M%S"))
    with open(path, "r", encoding="utf-8") as fh:
        data = json.load(fh)
else:
    data = {
        "name": "dsh-profile-web",
        "private": True,
        "dependencies": {},
        "dsh": {
            "profile": {
                "bundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"],
                "patchReload": "live",
            }
        },
    }

data.setdefault("dependencies", {})["dsh-lite-shell"] = "file:./packages/dsh-lite-shell"
profile = data.setdefault("dsh", {}).setdefault("profile", {})
bundles = profile.setdefault("bundles", ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"])
for required in ("@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"):
    if required not in bundles:
        bundles.insert(0, required)
if "dsh-lite-shell" not in bundles:
    bundles.append("dsh-lite-shell")

with open(path, "w", encoding="utf-8") as fh:
    json.dump(data, fh, indent=2, ensure_ascii=False)
    fh.write("\n")
PY

if [ ! -f "$PROFILE/cordis.patch.yml" ]; then
  cat > "$PROFILE/cordis.patch.yml" <<'EOF'
# dsh-lite-shell web profile: no user overrides.
[]
EOF
fi
if [ ! -f "$PROFILE/pnpm-workspace.yaml" ]; then
  cat > "$PROFILE/pnpm-workspace.yaml" <<'EOF'
packages:
  - .

nodeLinker: hoisted
autoInstallPeers: false
EOF
fi

# Replace the installed binary atomically: a running DSH Lite keeps using the
# old inode until it restarts instead of failing with ETXTBSY.
INSTALL_TMP="$DSH_HOME/bin/.dsh-lite-shell.$$"
cp -f "$BIN" "$INSTALL_TMP"
chmod +x "$INSTALL_TMP"
mv -f "$INSTALL_TMP" "$DSH_HOME/bin/dsh-lite-shell"

# Optional desktop integration: launcher + .desktop entry + icon.
# Shell-first: the desktop entry starts the native client, which launches the
# harness itself (dsh is not required on PATH).
DSH_HOME_ABS="$(cd "$DSH_HOME" && pwd)"
LOCAL_BIN="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_ROOT="$HOME/.local/share/icons/hicolor"
mkdir -p "$LOCAL_BIN" "$APP_DIR" \
  "$ICON_ROOT/32x32/apps" "$ICON_ROOT/128x128/apps" "$ICON_ROOT/512x512/apps"
LAUNCHER="$LOCAL_BIN/dsh-lite"
cat > "$LAUNCHER" <<LAUNCHER_EOF
#!/usr/bin/env bash
set -euo pipefail
export DSH_HOME="\${DSH_HOME:-$DSH_HOME_ABS}"
exec "$DSH_HOME_ABS/bin/dsh-lite-shell" "\$@"
LAUNCHER_EOF
chmod +x "$LAUNCHER"

cp -f "$ROOT/src-tauri/icons/32x32.png" "$ICON_ROOT/32x32/apps/dev.ecl.dsh-lite.png"
cp -f "$ROOT/src-tauri/icons/128x128.png" "$ICON_ROOT/128x128/apps/dev.ecl.dsh-lite.png"
cp -f "$ROOT/src-tauri/icons/icon.png" "$ICON_ROOT/512x512/apps/dev.ecl.dsh-lite.png"
DESKTOP_SRC="$ROOT/packaging/dev.ecl.dsh-lite.desktop.in"
if [ -f "$DESKTOP_SRC" ]; then
  sed -e "s|@EXEC@|$LAUNCHER|g" -e "s|@ICON@|dev.ecl.dsh-lite|g" "$DESKTOP_SRC" > "$APP_DIR/dev.ecl.dsh-lite.desktop"
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$ICON_ROOT" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

echo "installed plugin into $PROFILE"
echo "installed client to $DSH_HOME/bin/dsh-lite-shell"
echo "installed launcher $LAUNCHER and desktop entry $APP_DIR/dev.ecl.dsh-lite.desktop"
echo "now launch DSH Lite from the app menu (or run: dsh-lite)"
