#!/usr/bin/env bash
# Prepare an isolated DSH_HOME with a fresh web profile that loads the local
# dsh-lite-shell plugin. Safe: never touches ~/.dsh unless DSH_HOME is set.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DSH_HOME="${DSH_HOME:-$ROOT/.test-home}"
PROFILE="$DSH_HOME/profiles/web"

mkdir -p "$PROFILE/packages" "$PROFILE/node_modules" "$DSH_HOME/bin"

rm -rf "$PROFILE/packages/dsh-lite-shell"
cp -R "$ROOT/plugin" "$PROFILE/packages/dsh-lite-shell"
ln -sfn ../packages/dsh-lite-shell "$PROFILE/node_modules/dsh-lite-shell"

cat > "$PROFILE/package.json" <<'EOF'
{
  "name": "dsh-profile-web",
  "private": true,
  "dependencies": {
    "dsh-lite-shell": "file:./packages/dsh-lite-shell"
  },
  "dsh": {
    "profile": {
      "bundles": [
        "@deepseek-ai/dsh-base",
        "@deepseek-ai/dsh-web-app",
        "dsh-lite-shell"
      ],
      "patchReload": "live"
    }
  }
}
EOF

if [ ! -f "$PROFILE/cordis.patch.yml" ]; then
  cat > "$PROFILE/cordis.patch.yml" <<'EOF'
# dsh-lite-shell test profile: no user overrides.
[]
EOF
fi

cat > "$PROFILE/pnpm-workspace.yaml" <<'EOF'
packages:
  - .

nodeLinker: hoisted
autoInstallPeers: false
EOF

echo "test profile ready: $PROFILE"
