#!/usr/bin/env bash
# Prepare the site's hiring pool: seed a mock NYC world, ingest it into a
# scratch store, and export `gale --plain compare` as JSON.
#
#   site/scripts/playground.sh <gale-binary> <out-file>
#
# Needs jq. The output is committed (site/src/pool.json), so the site needs
# no build step to show it; rerun this (`make site-data`) when the engine,
# the policy or the seed data change.
set -euo pipefail

gale=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$gale" seed world --seed 42 --applicants 150 --out "$work/world" >/dev/null
export GALE_HOME="$work/home"
"$gale" db init >/dev/null
for f in schools vacancies applicants; do
  "$gale" ingest "$work/world/$f.jsonl" --schema doe --at 2026-06-01T09:00:00Z >/dev/null
done
"$gale" --plain compare | jq -c . >"$out"
