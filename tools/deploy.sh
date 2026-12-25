#!/usr/bin/env bash
# Puts fbill on https://fbill.situs.id. The first run also makes the database and the photo storage at Cloudflare and writes the
# database's id into wrangler.toml (commit that). Run it again for every change.
#
# Reads CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID from .env here or in the folder above, and SITUS_SESSION_SECRET from
# ../auth/.env. Prints none of them. Needs Node (for wrangler) and what tools/build.sh needs.
set -euo pipefail
cd "$(dirname "$0")/.."

value() { # value NAME file...: the first file that has it
  local name=$1 file found; shift
  for file in "$@"; do
    [ -f "$file" ] || continue
    found=$(sed -nE "s/^$name=//p" "$file" | head -1 | tr -d "\"'\r")
    [ -n "$found" ] && { printf %s "$found"; return; }
  done
  echo "$name is missing in: $*" >&2; exit 1
}
CLOUDFLARE_API_TOKEN=$(value CLOUDFLARE_API_TOKEN .env ../.env)
CLOUDFLARE_ACCOUNT_ID=$(value CLOUDFLARE_ACCOUNT_ID .env ../.env)
secret=$(value SITUS_SESSION_SECRET ../auth/.env)
export CLOUDFLARE_API_TOKEN CLOUDFLARE_ACCOUNT_ID WRANGLER_SEND_METRICS=false CI=1 NPM_CONFIG_USERCONFIG=/dev/null
wrangler() { npx --yes wrangler@4.177.0 "$@"; }

database() { wrangler d1 list --json | python3 -c 'import json,sys; print(next((d["uuid"] for d in json.load(sys.stdin) if d["name"] == "fbill"), ""))'; }
id=$(database)
if [ -z "$id" ]; then
  wrangler d1 create fbill --location apac >/dev/null
  id=$(database)
fi
[ -n "$id" ] || { echo "no database id" >&2; exit 1; }
sed -i.bak -E "s/^database_id = .*/database_id = \"$id\"/" wrangler.toml && rm wrangler.toml.bak
wrangler r2 bucket info fbill-photos >/dev/null 2>&1 || wrangler r2 bucket create fbill-photos --location apac

wrangler d1 migrations apply fbill --remote
secrets=$(mktemp) && trap 'rm -f "$secrets"' EXIT
secret=$secret python3 -c 'import json,os; print(json.dumps({"SESSION_SECRET": os.environ["secret"]}))' >"$secrets"
wrangler deploy --secrets-file "$secrets"
curl -fsS -o /dev/null -w 'https://fbill.situs.id answers %{http_code}\n' --retry 6 --retry-delay 10 --retry-all-errors https://fbill.situs.id/
