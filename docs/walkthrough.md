# Walkthrough: seed → ingest → match → change a trait → watch/diff → compare

This walks one mock NYC hiring market from nothing to a matching, changes a
teacher's status, and watches the matching change. Every command accepts
`--plain` for JSON. The end-to-end test
`alice_walks_through_seed_ingest_match_change_and_diff_on_fifty_applicants`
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

## 3. Match

```bash
gale match
```

```text
run 1  revision: 3 @ 2026-06-01T09:00:00.000000000Z  proposer: applicants  policy: doe-default 09b81501  seed: 0
  stable
  matched: 19/50 applicants  (19 of 41 seats in 33 vacancies filled)
  unmatched: 31
    eligible for nothing: 12 app:00002, app:00003, app:00005, … and 4 more
    lost out: 19 app:00004, app:00006, app:00010, … and 11 more
  unfilled seats: 22
    swd_7_12                 Manhattan      3
    …
  mean rank: applicants: 1.42  vacancies: 1.63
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
the license match.
Excessed teachers are ranked above everyone else (`excessed_priority =
"first"`), and a school breaks an exact tie by seniority in the vacancy's
license area before the lottery (`tiebreak = "seniority"`). The weights
and their meaning are in
[`crates/gale-match/policy/doe.toml`](../crates/gale-match/policy/doe.toml);
copy it to `$GALE_HOME/gale.toml`, or pass `--policy <file>`, to change any
of them. `--seed` changes only the lottery that breaks exact score ties.

## 4. Ask why

```bash
gale explain 1 app:00004
```

```text
app:00004 (Applicant 00004) (applicant): unmatched, lost out
  eligible vacancies: 3 (list keeps 20)
list:
   1. vac:75K140:005 (childhood_1_6 ict at 75K140)  score: -1.127
      distance_km -2.36  enrolment +0.07  hts -0.60  incumbent +1.50  need_index -0.74  stated +1.00
   …
proposals:
  round  1  app:00004 → vac:75K140:005  rejected (Outranked) in favour of app:00001
  round  2  app:00004 → vac:75K140:001  displaced in round 2 by app:00001
  round  3  app:00004 → vac:21K216:001  displaced in round 3 by app:00033
ineligible for 30 vacancies
  vac:02M104:001 (music general_ed at 02M104)  no valid NYSED certificate for license area `music` …
```

`gale explain <run> <vacancy>` works the same way from the school's side.

## 5. Change a trait

Applicant 00004 teaches at 75K140 and is excessed on June 2:

```bash
gale trait set app:00004 status --value '{"kind":"excessed_atr"}' --at 2026-06-02T09:00:00Z
```

## 6. Watch, or re-run and diff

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

## 7. Compare with a random draw

```bash
gale compare --as-of 3
```

```text
comparison  revision: 3 @ 2026-06-01T09:00:00.000000000Z  policy: doe-default  seed: 0
  50 applicants, 41 seats in 33 vacancies
                                       matched    random
  applicants placed                         19        20
  placed at their first choice              14        11
  mean rank, applicants' lists            1.42      1.80
  mean rank, vacancies' lists             1.63      3.15
  mean distance home to school, km       12.86     12.34
  blocking pairs                             0        34
  applicants with a better offer             0        20
```

`matched` is deferred acceptance on both sides' preferences. `random` gives
each applicant, in lottery order, a random open seat among the vacancies
they are qualified for. Both obey the same hard eligibility rules, and both
are measured against the same lists, which are not truncated here.

A blocking pair is an applicant and a vacancy who would both rather have
each other than what they got. The random draw fills about as many seats
(here one more: a stable matching is not the largest one), but it leaves 34
such pairs, and 20 applicants have somewhere better to go that would take
them. `--seed` changes the draw. `--plain` prints everything: both sides'
lists, both outcomes, every blocking pair and the rounds each took to form.
