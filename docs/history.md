# Hiring History

`gale history ingest <file.jsonl>` loads dated hiring events (vacancies, applications, offers, responses, hires, transfers, exits) into the `hist_event` table of `$GALE_HOME/gale.db`. `gale history check` reports which event kinds are there and what the missing ones rule out. Both take the global `--plain` for JSON.

All history enters through this one format. The mock feed fills it today; real NYC DOE data fills it later with no code change.

## Two clocks

- `at` is **when the event happened** (stored as `occurred_at`).
- The store **revision** is **when gale learned of it** (stored as `created_revision`). A file loads in one revision. The revision is stamped with `--at` (RFC 3339, default now), like `gale ingest --at`; replaying dated files, pass each file's day so `gale match` pins and the store's valid time line up.

A fit made as of revision `R` reads `HistEvent::list_known_at(valid_ts, R)`: events with `occurred_at <= valid_ts` and `created_revision <= R`. A back-dated event loaded after `R` stays invisible to it, however early it happened. This is the same convention as the trait graph's `GraphSnapshot::known_at` (see [`ingest.md`](ingest.md)); events are never closed, so there is no close to ignore.

## Record format

JSON Lines (UTF-8), one event per line; blank lines are ignored.

```jsonl
{"external_id":"ev-1","kind":"vacancy_open","at":"2024-03-01T00:00:00Z","school":"01M015","vacancy":"v-88","payload":{"area":"swd-7-12","seats":1}}
{"external_id":"ev-2","kind":"application","at":"2024-03-09T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88"}
{"external_id":"ev-4","kind":"offer_response","at":"2024-04-05T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88","outcome":"accepted"}
{"external_id":"ev-5","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00412","school":"01M015","outcome":"left","payload":{"by":"teacher"}}
```

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `external_id` | string (non-empty) | yes | Unique event id; the idempotency key |
| `kind` | string | yes | One of the kinds below; anything else rejects the file |
| `at` | RFC 3339 timestamp | yes | When the event happened |
| `teacher` | string | for teacher kinds | `external_id` of an existing node. Required for every kind except `vacancy_open` and `vacancy_close`, which must not have one |
| `school` | string | yes | `external_id` of an existing node |
| `vacancy` | string | no | Free-text vacancy reference (not a node) |
| `outcome` | string | no | Free text, e.g. `accepted`, `declined`, `left`, `excessed` |
| `payload` | any JSON | no | Extra detail, kept as is. `payload.supersedes` marks a correction |
| `source` | string | no | Provenance; defaults to `--source` |

Unknown fields are rejected, so a typo such as `teacher_id` fails loudly.

### Kinds

| Kind | Teacher | What it records |
|------|---------|-----------------|
| `vacancy_open` | no | A school posts a vacancy |
| `vacancy_close` | no | The vacancy closes (filled or withdrawn) |
| `application` | yes | A teacher applies |
| `offer` | yes | A school offers a teacher the job |
| `offer_response` | yes | The teacher accepts or declines (`outcome`) |
| `hire` | yes | The teacher is hired |
| `transfer` | yes | The teacher moves to the school |
| `exit` | yes | The teacher leaves the school (`outcome`, `payload.by`) |

The list is closed: the `hist_event.kind` column has a `CHECK` on it, and `gale_store::HistKind` mirrors it.

## Rules

- **Nodes first.** Teachers and schools must already be nodes in the graph (load them with `gale ingest`). They are resolved by `external_id`; an unknown one is an error on that line. Employment spells are not events: they arrive through `gale ingest` as `employed_at` edges.
- **One revision, all or nothing.** A file loads inside one SQLite transaction under one revision. Any bad line (malformed JSON, unknown `kind`, unknown node, missing or stray `teacher`, missing `school`, a bad `supersedes`, or a changed event) rolls back the whole file and reports the 1-based line number. Nothing is written.
- **Idempotent.** Reloading the same file changes nothing and allocates no revision, as with `gale ingest`. An event whose `external_id` is already stored with the same fact (every field but `source`) counts as `unchanged`, so reloading a renamed file is a no-op too.
- **Immutable.** An event never changes once stored. Sending a different fact under an existing `external_id` is an error.
- **Corrections.** A correction is a new event with its own `external_id` and `payload.supersedes` set to the `external_id` it replaces. The target must already be stored or appear earlier in the same file. The original row is untouched; readers decide which to believe.

  ```json
  {"external_id":"ev-5b","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00412","school":"01M015","outcome":"excessed","payload":{"by":"school","supersedes":"ev-5"}}
  ```

- **Provenance.** `source` is `mock:gale-seed@<sha>` for the mock feed or `doe:<file>` for DOE files. `gale history ingest` defaults it to `doe:<file name>`; pass `--source` to override it.

## The mock feed

`gale seed feed` (see [`walkthrough.md`](walkthrough.md#8-a-hiring-year-seed--feed--watch)) writes **one history file per day**, `<date>.history.jsonl`, next to that day's graph file `<date>.jsonl`. Per-day files keep the two clocks honest: replayed in order, each day's events are learned in that day's revision, after the graph rows that declare the teachers they name. Every event is stamped `<date>T09:00:00Z`, ids are `ev-<seed>-<n>` (numbered across the whole feed), and `source` is `mock:gale-seed@<sha>` of the binary that wrote it (also in `feed.json`).

| Kind | When | Fields |
|------|------|--------|
| `vacancy_open` | A posting goes up | `payload`: `seats`, `license_area`, `posting_end` |
| `vacancy_close` | Its last seat fills (`outcome` `filled`), or its window ended the day before with seats left (`withdrawn`, `payload.seats_left`) | |
| `application` | On a hiring day, for each vacancy on a looking teacher's ranked list (only eligible vacancies are listed) she has not applied to before | |
| `offer` | Each pair the matcher made on the previous day's graph | |
| `offer_response` | The same day, for every offer: `accepted` for the one she picks, `declined` (`payload.for` = `offer`, `stay` or `outside`) for the rest | |
| `hire` | The accepted offer; the same pair becomes the graph's hire rows | |
| `transfer` | A hire of a teacher employed at another school (`payload.from`) | |
| `exit` | Excessing (`outcome` `excessed`, `payload.by` `school`), resignations and employed teachers who take the outside option (`left`, `teacher`) | |

A teacher picks, among the offers she holds, staying at her school (if she has one) and the outside option, the one with the highest planted teacher utility from `truth.json` plus Gumbel noise of `truth.scale`, so a refit on offer responses can recover the coefficients. The matcher runs once per hiring day, so a teacher holds at most one offer at a time; she stops looking after she answers it. No `hire` is ever written without an `accepted` `offer_response` for the same teacher, school and vacancy.

## Table

Migration 0003 adds `hist_event`:

| Column | Type | Notes |
|--------|------|-------|
| `id` | integer | primary key |
| `external_id` | text | unique |
| `kind` | text | `CHECK` in the kinds above |
| `occurred_at` | text | canonical UTC timestamp, indexed |
| `teacher_id` | integer | references `nodes(id)`; null for vacancy events |
| `school_id` | integer | references `nodes(id)` |
| `vacancy_ref` | text | nullable |
| `outcome` | text | nullable |
| `payload_json` | text | nullable |
| `source` | text | provenance |
| `created_revision` | integer | references `revisions(revision)` |

Indexes: `occurred_at`, and `(teacher_id, occurred_at)`.

## Checking coverage

`gale history check` lists every kind with its count, first and last date, and how many of its events are corrections, then the overall date range. Each kind with no events is listed as a gap with what its absence rules out, for example:

```
4 events, 2024-03-01 to 2026-06-30
  vacancy_open          1  2024-03-01 to 2024-03-01
  vacancy_close         0
  application           1  2024-03-09 to 2024-03-09
  offer                 0
  ...
missing kinds (4):
  vacancy_close   no vacancy closings: vacancies count as open until filled, and time to fill cannot be measured
  offer           no offers: schools' choices among applicants are unobserved, so no offer-based (school-side) fit
  ...
```

With `--plain` the output is `{"kinds": [{"kind", "count", "corrections", "first", "last"}, …], "total", "first", "last", "gaps": [{"kind", "means"}, …]}`. The counts come from the store (`gale_store::HistCoverage`); what a gap means is domain knowledge and lives in `gale_doe::history`.

## From events to choice sets

`gale_sim::observe` turns history into the choice situations the conditional logit (`gale_sim::estimate`) is fitted on. It is pure: it takes in-memory rows, and `gale_doe::observe` reads the store into them (`sim_events` over `HistEvent::list_known_at(t, R)`, with a `Roster` of dense teacher and school indices). Employment going into each season (`Employment`) and option features (`FeatureRow`, one per teacher, school, season and side) come from the graph at the fit time.

- **Leakage guard.** `Observations::new(t, R_t, events, employment, features)` rejects, as an error, any event with `occurred_at > t` or `created_revision > R_t`, and any employment or feature row observed or learned after them. Read with `list_known_at(t, R_t)` and it never fires.
- **Corrections.** An event named by another's `payload.supersedes` is dropped; a chain of corrections leaves only the last.
- **Seasons.** One period per year. A season runs from 1 September to 31 August and is named for the year it ends (`gale_doe::observe::season_of`), so a mid-year move in November 2024 folds into the 2025 season.
- **Only kinds that exist.** Each evidence needs certain kinds; if one has no events, `Observations::build` returns `Built::Missing` with the kinds, and `gale_doe::observe::gaps_of` says what each rules out, instead of fitting on what is left.

| Evidence | Needs | Side | Choice set | Chosen |
|----------|-------|------|------------|--------|
| Offer response | `offer`, `offer_response` | teacher | at her first acceptance (else last decline) in the season: offers held then (received, not declined before), + stay if employed, + outside | the accepted offer, else stay, else outside |
| Application | `vacancy_open`, `application` | teacher | one binary choice per vacancy open while she applied (posted by her last application, not closed before her first) that she is eligible for (has a teacher-side feature row); a robustness check, never pooled | applied or not |
| Hire | `application`, `hire` | school | at each hire, the vacancy's applicants then (applied by that time, not yet hired there or elsewhere); sequential picks for multi-seat vacancies (exploded logit); a closed vacancy with seats left ends with the outside option | the hire; the empty seat |
| Transfer / exit | `transfer`, `exit` | teacher | every teacher employed going into the season: offers held at her decision + the school she moved to + stay + outside | the new school (a transfer, or an exit then a hire elsewhere: a move, not a leave); outside for an exit alone; stay otherwise. Exits with `payload.by = "school"` are left out and counted |

The outside option has utility 0: for a teacher, leaving the system; for a school, leaving the seat open. A teacher's own school is her stay option, so its teacher-side feature row carries the incumbency and tenure terms.

**Identification.** Observed choices are equilibrium outcomes: a teacher can only pick among the offers schools made. Teacher coefficients therefore come from choices among offers, not from all vacancies; using every vacancy as the choice set would read supply limits as distaste. Each evidence's definition (`Evidence::choice_set`) says so, and `Choices::logit` records it as the fit's `choice_set`.

## CLI usage

```bash
gale db init
gale ingest roster.jsonl                         # teachers and schools as nodes
gale history ingest hires-2024.jsonl             # source: doe:hires-2024.jsonl
gale history ingest feed/2026-06-15.history.jsonl --source mock:gale-seed@abc1234 --at 2026-06-15T09:00:00Z
cat hires-2024.jsonl | gale history ingest -     # from stdin
gale history check
gale --plain history check
```
