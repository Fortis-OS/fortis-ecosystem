#!/usr/bin/env bash
# Syntax-check and lint the extension's scripts (also run by CI).
# eslint is installed into a cache folder outside the repo, so the repo needs no node_modules;
# the config is copied next to it so its `import "globals"` resolves there.
set -euo pipefail
cd "$(dirname "$0")"
find src -name '*.js' -print0 | xargs -0 -n1 node --check
TOOLS="${FORTIS_LINT_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/fortis-eslint}"
if [[ ! -x "$TOOLS/node_modules/.bin/eslint" ]]; then
  mkdir -p "$TOOLS"
  npm install --prefix "$TOOLS" --no-save --no-audit --no-fund --silent eslint@9.39.4 globals@16.5.0
fi
cp eslint.config.mjs "$TOOLS/eslint.config.mjs"
"$TOOLS/node_modules/.bin/eslint" --config "$TOOLS/eslint.config.mjs" src
echo "extension: lint ok"
