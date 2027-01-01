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
