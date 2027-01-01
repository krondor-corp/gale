#!/usr/bin/env bash
# Prepare the site's hiring pool: seed a mock NYC world, ingest it into a
# scratch store, and export `gale --plain compare` as JSON.
#
#   site/scripts/playground.sh <gale-binary> <out-file>
#
# Needs jq. The output (site/src/pool.json and headline.json) is committed; rerun this (`make site-data`) when the engine,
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
# The home page's few numbers, so it need not carry the whole pool.
jq -c '{teachers: (.applicants | length), seats, matched: .deferred_acceptance.quality, random: .random.quality}' \
  "$out" >"$(dirname "$out")/headline.json"
