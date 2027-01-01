# Walkthrough: seed → ingest → embed → match → change a trait → watch/diff → a hiring year

This walks one mock NYC hiring market from nothing to a matching, changes a
teacher's status, and watches the matching change. Every command accepts
`--plain` for JSON. The end-to-end test
`alice_walks_through_seed_ingest_embed_match_change_and_diff_on_fifty_applicants`
in `crates/gale-cli/tests/cli.rs` runs the same steps and checks that the
stored matchings are stable.

Use a scratch home so nothing touches `~/.gale`:

```bash
export GALE_HOME=$(mktemp -d)
```

## 1. Seed a world

```bash
gale seed world --seed 42 --applicants 50 --out world/
```

```text
seeded world (seed 42, as of 2026-06-01) world/
  applicants: 50  schools: 9  vacancies: 33  seats: 41
```

The world describes June 1, 2026: postings are open around that date, and
some applicants have expired certificates or pending fingerprints by design.

## 2. Ingest it

```bash
gale db init
for f in schools vacancies applicants; do
  gale ingest world/$f.jsonl --schema doe --at 2026-06-01T09:00:00Z
done
```

Each file becomes one revision (1, 2, 3). **Pass `--at`.** A run checks the
hard eligibility rules (posting windows, certificate expiry, the Open Market
window) on the *valid time of the revision it is pinned to*, the latest batch
timestamp the store had reached. Without `--at`, the batch is stamped today,
and a world seeded for June 1 may have every posting closed.

## 3. Embed the free text

```bash
gale embed
```

Applicant statements, school needs and vacancy descriptions become vectors.
A run uses them for the `semantic` term of both sides' scores; without
embeddings that term is simply 0.

## 4. Match

```bash
gale match
```

```text
run 1  revision: 3 @ 2026-06-01T09:00:00.000000000Z  proposer: applicants  policy: doe-default 83e405bf  seed: 0
  stable
  matched: 19/50 applicants  (19 of 41 seats in 33 vacancies filled)
  unmatched: 31
    eligible for nothing: 12 app:00002, app:00003, app:00005, … and 4 more
    lost out: 19 app:00004, app:00006, app:00010, … and 11 more
  unfilled seats: 22
    swd_7_12                 Manhattan      3
    …
  mean rank: applicants: 1.37  vacancies: 1.53
```

What happened:

1. The graph was read as the store knew it at revision 3 and turned into
   typed applicants, schools and vacancies (`gale_doe::Market`).
2. For every applicant and vacancy, the other side was filtered by
   `gale_doe::eligible`, scored by the policy (below), ranked, and cut to
   `--list-len` (20).
3. Applicants proposed (`--proposer employers` lets schools propose) and
   `gale-engine` ran deferred acceptance; its stability check found no
   blocking pair.
4. The run was stored: revision, valid time, policy and its hash, proposer,
   seed, both sides' lists with scores, the proposal trace, every
   assignment, and the stability result. `gale runs list` and
   `gale runs show 1` read it back.

"Eligible for nothing" applicants passed the hard rules for no vacancy;
"lost out" applicants were eligible somewhere but every vacancy they listed
filled up with applicants it ranked higher.

Pin a run elsewhere with `--as-of 2` (a revision) or
`--as-of 2026-06-01T12:00:00Z` (a time).

### The policy

Each side scores the other as a weighted sum. Applicants weigh their own
stated `prefers` traits, distance, same borough, hard-to-staff, enrolment,
need index and whether it is their current school; schools weigh their
stated preferences, experience, excessed status, the bilingual extension and
the license match. Both add graph (Jaccard) and embedding similarity.
Excessed teachers are ranked above everyone else (`excessed_priority =
"first"`), and a school breaks an exact tie by seniority in the vacancy's
license area before the lottery (`tiebreak = "seniority"`). The weights
and their meaning are in
[`crates/gale-match/policy/doe.toml`](../crates/gale-match/policy/doe.toml);
copy it to `$GALE_HOME/gale.toml`, or pass `--policy <file>`, to change any
of them. `--seed` changes only the lottery that breaks exact score ties.

## 5. Ask why

```bash
gale explain 1 app:00004
```

```text
app:00004 (Applicant 00004) (applicant): unmatched, lost out
  eligible vacancies: 3 (list keeps 20)
list:
   1. vac:75K140:005 (childhood_1_6 ict at 75K140)  score: -0.812
      distance_km -2.36  enrolment +0.07  graph +0.08  hts -0.60  incumbent +1.50  need_index -0.74  semantic +0.24  stated +1.00
   …
proposals:
  round  1  app:00004 → vac:75K140:005  rejected (Outranked) in favour of app:00001
  round  2  app:00004 → vac:75K140:001  displaced in round 2 by app:00001
  round  3  app:00004 → vac:21K216:001  rejected (Outranked) in favour of app:00016, app:00024
ineligible for 30 vacancies
  vac:02M104:001 (music general_ed at 02M104)  no valid NYSED certificate for license area `music` …
```

`gale explain <run> <vacancy>` works the same way from the school's side.

## 6. Change a trait

Applicant 00004 teaches at 75K140 and is excessed on June 2:

```bash
gale trait set app:00004 status --value '{"kind":"excessed_atr"}' --at 2026-06-02T09:00:00Z
```

## 7. Watch, or re-run and diff

`gale watch` runs a match, then polls the store revision (every `--interval`
seconds, default 2) and re-runs and diffs whenever it moves. Start it before
the change above, in another terminal:

```bash
gale watch --interval 1
```

It prints the baseline run, then for each change the new run and its diff.
Under `--plain` it prints one JSON object per line. `--max-changes N` stops
it after N re-runs.

Or re-run and compare by hand:

```bash
gale match
gale diff 1 2
```

```text
2 moved, 1 gained a match, 0 lost one, 47 unchanged; 1 trait changes between the pins
app:00001 (Applicant 00001): vac:75K140:001 → vac:02M104:001
    because (chain via app:00029 → app:00004) app:00004 status: {…"current_doe"…} → {"kind":"excessed_atr"}
app:00004 (Applicant 00004): unmatched → vac:75K140:005
    because (own trait) app:00004 status: {…"current_doe"…} → {"kind":"excessed_atr"}
app:00029 (Applicant 00029): vac:75K140:005 → vac:75K140:001
    because (rival app:00004) app:00004 status: {…"current_doe"…} → {"kind":"excessed_atr"}
```

Now excessed, applicant 00004 tops 75K140's lists and takes a seat;
00029, displaced, takes the seat 00001 held; 00001 falls to a music seat.

A diff compares the two runs' pinned graphs. A change plausibly caused a
move when it is on the applicant, on the vacancy it left or got (or their
schools), on a rival who took its old seat or held its new one, or, failing
those, on the nearest applicant along a chain of rivals. A change of policy
or proposer between the runs is reported as well.

## 8. A hiring year: seed → feed → watch

Steps 1–7 change one trait by hand. `gale seed feed` changes the graph the
way a hiring year would, one dated revision per day, so `gale watch` and
`gale diff` can be exercised as in real use. The end-to-end test
`alice_feeds_a_seeded_world_from_march_to_october_replays_it_and_diffs_two_june_days`
in `crates/gale-cli/tests/feed.rs` runs these steps on 200 applicants and
checks the diff between two June days against a checked-in list.

```bash
export GALE_HOME=$(mktemp -d)
gale seed world --seed 42 --applicants 200 --out world/
gale seed feed --seed 7 --from 2026-03-01 --to 2026-10-31 --world world/ --out feed/
```

```text
fed 245 days, 2026-03-01 to 2026-10-31 (seed 7, world seed 42) feed/
  hiring days: 31  applicants: 322  vacancies: 386
  graph revisions: 191  history revisions: 191
  application     4031
  exit            46
  hire            101
  offer           280
  offer_response  280
  transfer        16
  vacancy_close   347
  vacancy_open    386
```

`feed/` holds, for every day, `<date>.jsonl` (graph rows for `gale ingest
--schema doe`) and `<date>.history.jsonl` (events for `gale history
ingest`), either of which may be empty, plus `feed.json` (seed, dates,
counts, data and file hashes). The first day's file also holds the world's
schools and applicants, so the feed replays into an empty store on its own;
a world vacancy goes up on its posting day. The calendar is
[`data/seed/calendar.toml`](../data/seed/calendar.toml):

- **All year:** new certificates (new applicants), certificates lapsing on
  their expiry date (`active: false`), withdrawals (`seeking: false`).
- **March to May:** vacancy postings ramp up.
- **June:** excessing. Schools lose positions, and their least senior
  teachers become `excessed_atr`, leave `employed_at` and look again.
- **June to August:** the Open Market Transfer window opens and closes
  (`open_market` set and unset on transfer applicants; postings carry the
  same window), and hiring days come twice a week.
- **September to October:** late postings, weekly hiring, a few
  resignations.

On a hiring day the feed runs the matcher (the DOE default policy, with
embeddings, applicants proposing) on the previous day's graph. Every pair it
makes is an offer; each teacher accepts it, stays at her school, or takes the
outside option, whichever the planted teacher utility in `world/truth.json`
plus Gumbel noise ranks first. An accepted offer is a hire: the vacancy's
`seats` go down, the teacher is `employed_at` the school, and she stops
looking (`seeking: false`, which leaves her out of later markets). A teacher
who declines stops looking too. No hire is made for a pair the engine did
not produce. The same world, seed and dates give byte-identical files.

Load the first day (the world), start `gale watch`, then replay the other
days from another terminal. Pass each day as `--at`, so revisions, runs and
the eligibility rules see the simulated date:

```bash
gale db init
gale ingest feed/2026-03-01.jsonl --schema doe --at 2026-03-01T09:00:00Z
gale watch --interval 1          # terminal 1
```

```bash
source=$(jq -r .source feed/feed.json)   # terminal 2
for f in feed/????-??-??.jsonl; do
  d=$(basename "$f" .jsonl)
  gale ingest "$f" --schema doe --at "${d}T09:00:00Z"
  gale history ingest "feed/$d.history.jsonl" --source "$source" --at "${d}T09:00:00Z"
done
```

Re-ingesting the first day is a no-op. `gale watch` re-runs and diffs
whenever it sees the revision move. An empty file makes no revision, so the
store ends at one revision per non-empty file (`graph_days + history_days`
in `feed.json`). Afterwards, any two days can be compared by pinning a run
to each (use the run ids `gale match` prints; `gale watch` stored runs too):

```bash
gale match --as-of 2026-06-22T09:00:00Z     # run A
gale match --as-of 2026-06-26T09:00:00Z     # run B
gale diff A B
```

Across hiring days most moves are teachers hired or gone (off the market,
so `lost` a match in the later run) and the rivals who take the seats they
held (`gained`). `gale history check` lists every event kind; see
[`history.md`](history.md) for what the feed writes.
