# Vendored Data Sources

The CSV files under `data/` are vendored from public New York City and New York
State datasets so `gale` builds and tests offline without hitting the network.
Run `make refresh-data` (`scripts/refresh-data.py`) to re-fetch and rebuild them.

> **Vintage note:** The NYC school skeleton (`data/nyc/schools.csv`) is
> **2019–2021 vintage** (2019–2020 point locations joined to the 2020–2021
> demographic snapshot). It is intended to look plausible for seeding and
> simulation, not to serve as a current directory of open NYC DOE schools.

## `data/nyc/schools.csv`

- **Rows:** 1860
- **Retrieved:** 2027-01-01
- **SHA-256:** `c5f635b12ac233e60edf99c9c88dba783ae5ea720e005c9bad9b755d74804ea9`
- **Sources:**
  - NYC Open Data — *2019 - 2020 School Point Locations* (`a3nt-yts4`):
    `https://data.cityofnewyork.us/resource/a3nt-yts4.csv?$limit=50000`
  - NYC Open Data — *2020-2021 Demographic Snapshot School* (`vmmu-wj3w`):
    `https://data.cityofnewyork.us/resource/vmmu-wj3w.csv?$limit=50000`
- **Licence / Terms of Use:** Public data published by the NYC Department of
  Education under the NYC Open Data Law (Local Law 11 of 2012); provided free of
  charge and without reuse restrictions under the NYC Open Data Terms of Use
  (`https://www.nyc.gov/opendata/`).
- **Derivation:** Deduplicated on DBN (`ats_code`), inner-joined on DBN to the
  latest school-year row in the demographic snapshot (`2020-21`, with one
  `2019-20` fallback). `district` uses `adimindist` (matching the 2-digit DBN
  prefix, including Districts 75, 79, and 84). `borough` maps `boronum`
  (`1=M, 2=X, 3=K, 4=Q, 5=R`), falling back to the DBN's third character for
  out-of-city District 75 sites (`75Q256`). `band` (`elementary`, `middle`,
  `high`, `k8`, `6-12`, `k12`) is derived from which `grade_*` enrollment
  columns are nonzero. `lat`/`lon` come from the point geometry (`the_geom`);
  a school whose point falls outside the five boroughs takes the centroid of
  its district's other schools. `enrolment` is `total_enrollment` and
  `need_index` is the Economic Need Index as a 0–1 fraction (`Above 95%` is
  `0.950`).

## `data/nysed/titles.csv`

- **Rows:** 191
- **Retrieved:** 2027-01-01
- **SHA-256:** `1e35b92c01d10c9071eb83cb2e4f533d326e4379ffa43a34934b0176843b875e`
- **Sources:**
  - NYSED Office of Teaching Initiatives — *Certificate Titles and Codes*:
    `https://www.nysed.gov/teaching-initiatives/certificate-titles-and-codes`
  - NYSED Office of Teaching Initiatives — *Classroom Teacher Chart of Titles*:
    `https://www.nysed.gov/teaching-initiatives/classroom-chart-titles`
    (current replacement for `https://www.highered.nysed.gov/tcert/certificate/classroomtitles.html`, which now 301-redirects
    to `https://www.nysed.gov/teaching-initiatives`)
- **Licence / Terms of Use:** Public New York State Education Department
  regulatory and reference information, subject to the NYSED Terms of Use
  (`https://www.nysed.gov/terms-of-use`).
- **Derivation:** Active Classroom Teaching Certificate Titles, Grade
  Level/Subject Extension Titles, and World Language titles from NYSED's
  Classroom Chart of Titles matched to their official 4-digit codes in
  *Certificate Titles and Codes*, plus active CTE 7–12 classroom titles from
  the code table. Each title is normalized to a `grade_span` (`all`, `birth-2`,
  `birth-6`, `1-6`, `5-6`, `5-9`, `5-12`, `7-9`, `7-12`) and classified into
  `area` (`childhood`, `ela`, `math`, `science`, `social_studies`, `swd`,
  `tesol`, `bilingual_ext`, `arts`, `pe`, `cte`, `other`).

## NYSED teacher staffing and turnover (`data/nysed/staff_nyc.csv`, `data/nysed/turnover_trend.csv`, `data/nysed/dbn_crosswalk.csv`)

> **Read this first.** These are school- and district-level aggregates. They
> can check that a simulated world looks plausible in aggregate; they are
> **not** evidence about any individual teacher, and no individual-level public
> data exists. **NYSED publishes no school-level teacher turnover for NYC DOE
> (non-charter) schools**: turnover exists only for the 32 community school
> districts, District 75, the citywide total, and charter schools. School-level
> validation of predicted churn against real NYSED turnover is therefore **not
> possible** for DOE schools; only district-level (33 units) or charter-school
> comparisons are, and the NYSED definition (below) does not count moves
> between DOE schools at all.

- **Retrieved:** 2027-01-01
- **Downloads** (read with `mdb-export` from mdbtools):
  - `https://data.nysed.gov/files/studed/24-25/STUDED2025.zip` — 11,823,731 bytes, SHA-256 `5ffaacef06d604d42a9e665802253657258a9d72ed6ad3c71b9d159d9f3e9030`
  - `https://data.nysed.gov/files/studed/21-22/studed2022.zip` — 11,056,404 bytes, SHA-256 `8bdde399750544e8110e39e73919d4232c1d216b3cfa028c83b83414bd1f1935`
  - `https://data.nysed.gov/files/studed/18-19/studed2019.zip` — 5,382,843 bytes, SHA-256 `d5a5ec4ef9ed3fb7bfe13f03f0fb265964e37b326787d4efd7a98225651f7aa3`
  - `https://data.nysed.gov/files/essa/24-25/SRC2025.zip` — 390,458,081 bytes, SHA-256 `fe9d2e0e2a365077560d6f7656c4a94e273d154d92bcd02d24f19f587b60e67a`
  - NYC Open Data — *2019 - 2020 School Locations* (`wg9x-4ke6`, LCGMS):
    `https://data.cityofnewyork.us/resource/wg9x-4ke6.csv?$limit=50000` (only `system_code` and `beds` are used)
- **Licence / Terms of Use:** NYSED public data subject to the NYSED Terms of
  Use (`https://www.nysed.gov/terms-of-use`); LCGMS under the NYC Open Data
  Terms of Use (`https://www.nyc.gov/opendata/`).

### Layout of the downloads

- Each STUDED zip holds a ReadMe (`.doc`, or `.pdf` from 2024-25) and the same
  database twice, as `.mdb` and `.accdb` (about 50 MB each). Tables:
  `Attendance`, `Average Class Size`, `BOCES and N/RC`, `Free Reduced Price
  Lunch`, `Institution Grouping`, `Instructional_Modalities`, `Staff`,
  `Suspensions` (`Instructional_Modalities` is absent from `studed2019`).
- Each database carries **three school years** (`YEAR` 2025 = 2024-25):
  `STUDED2025` has 2023–2025, `studed2022` has 2020–2022, `studed2019` has
  2018–2019 only. The vendored trend takes each year from the newest zip that
  has it. Older zips are lower-case (`studed2022.zip`); the issue's guessed
  `.../21-22/STUDED2022.zip` is a 404.
- Turnover lives in `Staff`: `ENTITY_CD, SCHOOL_NAME, YEAR, DISTRICT_CD,
  DISTRICT_NAME, CSO_NAME, STREET, CITY, PHONE, GRADE_RANGE, NUM_PRINC,
  NUM_TEACH, NUM_COUNSELORS, NUM_SOCIAL, PER_ATTEND, PER_TURN_ALL,
  PER_TURN_FIVE_YRS` (the ReadMe calls the name column `ENTITY_NAME`; the
  database says `SCHOOL_NAME`). Rates are whole percents. The `YEAR` 2025
  turnover is the 2023-24 → 2024-25 transition.
- `ENTITY_CD` is the 12-digit BEDS code: digits 1–2 county (NYC: 31 M, 32 X,
  33 K, 34 Q, 35 R; 30 citywide), 3–4 community school district, 7–8 `86` for a
  charter, 9–12 `0000` for a district. For DOE schools the DBN is legible in
  it (`310200011475` = `02M475`; District 75 codes `3075...` carry the borough
  in digit 9). NYSED's web pages use a different id, `INSTITUTION_ID`
  (`800000046741` = Stuyvesant), which only the SRC tables carry.
- In the 2024-25 `Staff` table, **0 of 1593 NYC DOE school
  rows have `PER_TURN_ALL`** (nor `PER_TURN_FIVE_YRS` or `PER_ATTEND`);
  210 NYC charter schools and all 34 NYC district-level rows
  do. The per-school web view (`studenteducator.php?instid=...`) shows the same
  gap. Every year from 2017-18 on has the same gap.
- The SRC (ESSA Report Card) 2024-25 zip is large (390 MB
  zipped, about 1.6 GB `.mdb`). Its `Inexperienced Teachers and Principals`
  and `Teachers Teaching Out of Certification` tables are school-level for DOE
  schools (1591 of 1593 have `PER_TEACH_INEXP`) and carry
  `INSTITUTION_ID` next to `ENTITY_CD`. "Inexperienced" means fewer than
  **four** years in the position, not STUDED's fewer than **five** years of
  experience.

### Turnover definition and how it differs from gale's "left this school"

NYSED glossary (`https://data.nysed.gov/glossary.php?report=studed`):
*"Teacher Turnover Rate for a specified school year is the count of those
teachers in the prior school year who did not return to a teaching position in
the district in the current school year expressed as a percentage. Teachers
must have been reported in the SIRS Course Instructor Assignment template."*

- **In-district moves do not count**, and for NYC "the district" is the whole
  NYC DOE: the 33 community/D75 district rows' `NUM_TEACH` sum exactly to the
  citywide row, and their teacher-weighted mean turnover equals the citywide
  rate within rounding (2024-25: 13.5% vs 13%). If a move between community
  districts counted, that mean would sit above the citywide rate. (Inferred
  from the numbers; NYSED does not say so.)
- **Counted as turnover:** leaving NYC DOE teaching for any reason — quitting,
  retiring, moving to a charter or another district, or moving into a
  non-teaching role (assistant principal, coach) in the DOE.
- **gale's "left this school"** (moved or left) also counts moves between DOE
  schools (Open Market transfers, excessing), which NYSED leaves out. NYSED's
  rate is therefore a **lower bound** on "left this school", and the gap is
  transfers between schools, which no public source measures. For a charter
  school, where the LEA is usually the school, the two definitions are close.
- Denominator is the prior year's teachers; the "fewer than five years"
  bucket is years of experience, not years at the school.

### Statewide and citywide targets (from the vendored trend)

The issue's snippet ranges (all teachers about 11–14%, under five years about
20–23%) hold for every year except 2020-21, the pandemic year (10% and 17%).

All public schools, New York State:

| Year | Teachers | Turnover, all | Turnover, <5 yrs |
|------|---------:|--------------:|-----------------:|
| 2017-18 | 198778 | 11% | 20% |
| 2018-19 | 204523 | 11% | 21% |
| 2019-20 | 205510 | 12% | 22% |
| 2020-21 | 211325 | 10% | 17% |
| 2021-22 | 213853 | 14% | 22% |
| 2022-23 | 214159 | 14% | 22% |
| 2023-24 | 215701 | 13% | 21% |
| 2024-25 | 216139 | 13% | 23% |

NYC DOE citywide (`300000010000`, NYC CHANCELLOR'S OFFICE):

| Year | Teachers | Turnover, all | Turnover, <5 yrs |
|------|---------:|--------------:|-----------------:|
| 2017-18 | 66827 | 14% | 18% |
| 2018-19 | 70383 | 14% | 19% |
| 2019-20 | 70521 | 14% | 19% |
| 2020-21 | 71245 | 10% | 14% |
| 2021-22 | 71616 | 15% | 17% |
| 2022-23 | 69768 | 16% | 19% |
| 2023-24 | 70391 | 15% | 18% |
| 2024-25 | 71622 | 13% | 22% |

### `data/nysed/staff_nyc.csv`

- **Rows:** 1909 — **SHA-256:** `c98df535e75184f959c6fb1893c1ebd13578082f3e8a6f85160dcd63d5dbb294`
- 2024-25 (`year` 2025), every NYC entity in STUDED `Staff` or SRC
  `Inexperienced Teachers and Principals`, plus the statewide row.
- Columns: `beds_cd, institution_id, name, kind` (`state`, `district`,
  `school` = DOE school, `charter`), `year, num_teach, per_teach_attend,
  per_turn_all, per_turn_five_yrs` (STUDED `Staff`), `per_teach_inexp` (SRC,
  under four years in position), `per_out_cert` (SRC). Empty = not reported.

### `data/nysed/turnover_trend.csv`

- **Rows:** 280 — **SHA-256:** `2b03f77d98744d79aec08f07379f4fa6716396e6f170f50a7e7ec32648ca3eac`
- The statewide row and the 34 NYC district-level rows (citywide, 32 community
  school districts, District 75) for 2017-18 to 2024-25 (`year` 2018–2025).
- Columns: `year, beds_cd, name, num_teach, per_teach_attend, per_turn_all,
  per_turn_five_yrs`.

### `data/nysed/dbn_crosswalk.csv`

- **Rows:** 1860 (one per DBN in `data/nyc/schools.csv`) —
  **SHA-256:** `6c667aa79111edbf8ea5d656743c3176c51402b6f68857802f69f3f8ada8d4bd`
- **Method:** DBN → BEDS from NYC DOE's own LCGMS table (*2019 - 2020 School
  Locations*, the skeleton's vintage), then looked up in NYSED's 2024-25
  `Staff` and SRC tables for `institution_id` and NYSED's name. No name
  matching decides a match: fuzzy names proved unreliable for charters, which
  were renamed (e.g. *Bedford Stuyvesant Collegiate* → *Uncommon Bed-Stuy
  East*). As a check, the DBN-in-BEDS rule above agrees with LCGMS for all but
  two community-district schools (`04M310`, `13K594`), whose BEDS codes
  carry a different district than their DBN.
- Columns: `dbn, beds_cd, institution_id, status, nysed_name,
  name_similarity` (0–1, normalized name similarity between the skeleton and
  NYSED names).
- **Match rate: 1782 of 1860 NYC schools
  (95.8%)** have a BEDS code present in NYSED 2024-25 data.
  Of these, 45 have `status = matched_name_differs`
  (similarity < 0.5): most are renamings, but some DBNs were **reused** for a different school after a
  closure (e.g. `02M655`, `08X424`, `30Q555`), so treat these as suspect.
  In the other direction, 1782 of
  1874 NYSED 2024-25 NYC school and charter entities
  (95.1%) map to a skeleton DBN; of the rest,
  73 first report in 2021-22 or later (opened after the skeleton's
  vintage).
- **Unmatched causes:**
  - `not_in_nysed_2025` (51): BEDS known, but the school is absent from
    2024-25 NYSED data; 51 of them report in an earlier STUDED year
    (2017-18 to 2023-24) and then stop, i.e. closed or merged
    (32 are charters).
  - `no_beds` (27): no school-level BEDS code. These are stand-alone Pre-K
    centers (NYSED does not report them as schools), the District 79
    alternative programs (not separate NYSED entities under District 79 codes;
    Judith S. Kaye School, `79M331`, reports under a District 4 code,
    `310400010310`), and one District 75 program (`75M501`) whose LCGMS
    code is the D75 district itself.
- **Does it support validation?** The crosswalk does, for the
  1782 matched schools and for every SRC school-level measure. Turnover
  does not, at school level: only matched **charter** schools carry NYSED
  turnover. School risk can be checked against district turnover (33 units),
  charter turnover, or the SRC share of inexperienced teachers as a proxy for
  churn. None of these measures transfers between DOE schools.

## `site/src/nyc-boroughs.json`

- **What:** outlines of the five boroughs, for the map on the site's "Try it" page. Nothing in the engine reads it.
- **Source:** NYC Open Data, *Borough Boundaries*: `https://data.cityofnewyork.us/resource/gthc-hcne.geojson`
- **Retrieved:** 2027-01-01
- **Transformations** (`scripts/borough_outlines.py`, run by hand with `uv run --no-project scripts/borough_outlines.py`): islets whose bounding box is under 0.012° are dropped, each ring is simplified (Douglas-Peucker, 0.0006°) and coordinates are rounded to four decimals.
