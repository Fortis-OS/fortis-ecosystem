#!/usr/bin/env bash
# Get the Firefox build signed by Mozilla as an unlisted (self-distributed) add-on, so release
# Firefox keeps it across restarts. Needs an addons.mozilla.org API key:
#   https://addons.mozilla.org/developers/addon/api/key/
# put in ~/.config/fortis/amo.env (chmod 600) as
#   AMO_JWT_ISSUER=user:12345:67
#   AMO_JWT_SECRET=...
# or exported in the environment. Bump "version" in manifest.base.json before each new signing.
set -euo pipefail
cd "$(dirname "$0")"
ENV_FILE="${XDG_CONFIG_HOME:-$HOME/.config}/fortis/amo.env"
if [ -z "${AMO_JWT_ISSUER:-}" ] && [ -f "$ENV_FILE" ]; then
  set -a; . "$ENV_FILE"; set +a
fi
: "${AMO_JWT_ISSUER:?set AMO_JWT_ISSUER (or put it in $ENV_FILE)}"
: "${AMO_JWT_SECRET:?set AMO_JWT_SECRET (or put it in $ENV_FILE)}"

./build.sh
npx --yes web-ext@8 sign --source-dir dist/firefox --artifacts-dir web-ext-artifacts \
  --channel unlisted --api-key "$AMO_JWT_ISSUER" --api-secret "$AMO_JWT_SECRET"
echo
echo "Install: Firefox → about:addons → gear → Install Add-on From File… →"
ls -t "$PWD"/web-ext-artifacts/*.xpi | head -1
