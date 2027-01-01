#!/usr/bin/env bash
# Prepare the site's playground data: for each world, seed it, ingest it into
# a scratch store, and export `gale --plain compare` as JSON.
#
#   site/scripts/playground.sh <gale-binary> <out-dir>
#
# Needs jq. The output is committed (site/src/playground), so the site needs
# no build step to show it; rerun this (`make site-data`) when the engine,
# the policy or the seed data change.
set -euo pipefail

gale=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
out=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
rm -f "$out"/*.json

# export <name> <as_of> <title> <setup> <file>…: one world from ingest files.
export_world() {
  local name=$1 as_of=$2 title=$3 setup=$4
  shift 4
  export GALE_HOME="$work/$name.home"
  "$gale" db init >/dev/null
  for f in "$@"; do
    "$gale" ingest "$f" --schema doe --at "$as_of" >/dev/null
  done
  "$gale" --plain compare | jq -c . >"$out/$name.json"
  jq -n -c --arg name "$name" --arg title "$title" --arg setup "$setup" \
    '{name: $name, title: $title, setup: $setup}' >>"$work/index.jsonl"
}

# Planted scenarios: a handful of teachers, with a known right answer.
for name in capacity-two excessed-priority seniority-tiebreak expired-initial-excluded; do
  dir="$work/$name"
  "$gale" seed scenario "$name" --out "$dir" >/dev/null
  setup=$("$gale" --plain seed scenario --list | jq -r --arg n "$name" '.scenarios[] | select(.name == $n) | .setup')
  export_world "$name" "$(jq -r .as_of "$dir/expect.json")" "Scenario: $name" "$setup" "$dir/ingest.jsonl"
done

# Seeded mock worlds: real NYC schools, synthetic applicants.
for n in 50 150; do
  dir="$work/world-$n"
  "$gale" seed world --seed 42 --applicants "$n" --out "$dir" >/dev/null
  export_world "world-$n" 2026-06-01T09:00:00Z "Mock NYC world: $n applicants" \
    "A seeded mock hiring pool on June 1, 2026: real NYC schools, synthetic applicants and vacancies (seed 42)." \
    "$dir/schools.jsonl" "$dir/vacancies.jsonl" "$dir/applicants.jsonl"
done

jq -s -c '{worlds: .}' "$work/index.jsonl" >"$out/index.json"
