"""NYSED teacher staffing/turnover extract and the DBN -> BEDS crosswalk.

Imported by `refresh-data.py`. Reads three NYSED downloads and one NYC Open
Data table:

  - STUDED (Student and Educator) Access databases: staff counts, teacher
    attendance and teacher turnover. Each zip carries three school years.
  - SRC (ESSA Report Card) Access database: inexperienced teachers and
    teachers teaching out of certification, plus NYSED's web `INSTITUTION_ID`.
  - NYC DOE *2019 - 2020 School Locations* (LCGMS), which lists each DBN's
    12-digit BEDS code.

The Access files are read with `mdb-export` from mdbtools
(`sudo apt-get install mdbtools`).

Outputs:
  - data/nysed/staff_nyc.csv       2024-25 snapshot, NYC entities + statewide
  - data/nysed/turnover_trend.csv  statewide + NYC district rows, 2017-18..2024-25
  - data/nysed/dbn_crosswalk.csv   one row per DBN in data/nyc/schools.csv
"""

from __future__ import annotations

import csv
import difflib
import hashlib
import io
import re
import shutil
import subprocess
import tempfile
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

STUDED_ZIPS = {
    # Each STUDED zip carries its own year and the two before it; take every
    # year from the newest zip that has it.
    "STUDED2025": "https://data.nysed.gov/files/studed/24-25/STUDED2025.zip",
    "studed2022": "https://data.nysed.gov/files/studed/21-22/studed2022.zip",
    "studed2019": "https://data.nysed.gov/files/studed/18-19/studed2019.zip",
}
SRC_ZIP_NAME = "SRC2025"
SRC_ZIP_URL = "https://data.nysed.gov/files/essa/24-25/SRC2025.zip"
SNAPSHOT_YEAR = "2025"  # NYSED YEAR 2025 = school year 2024-25
TREND_YEARS = ("2018", "2019", "2020", "2021", "2022", "2023", "2024", "2025")

NYC_LCGMS_DATASET = "wg9x-4ke6"
NYC_LCGMS_URL = (
    f"https://data.cityofnewyork.us/resource/{NYC_LCGMS_DATASET}.csv?$limit=50000"
)

STATEWIDE_BEDS = "111111111111"

# A structural or LCGMS match whose names agree less than this is flagged: the
# DBN was usually renamed, or reused for a different school after a closure.
NAME_AGREEMENT = 0.5


@dataclass
class Extract:
    staff_rows: list[tuple[object, ...]]
    trend_rows: list[tuple[object, ...]]
    crosswalk_rows: list[tuple[object, ...]]
    zip_hashes: dict[str, tuple[str, int]]  # name -> (sha256, bytes)
    stats: dict[str, int]


def beds_kind(beds: str) -> str:
    """Classify a 12-digit BEDS code (NYSED STUDED ReadMe, "ENTITY_CD")."""
    if beds == STATEWIDE_BEDS:
        return "state"
    if beds[8:] == "0000":
        return "district"
    if beds[6:8] == "86":
        return "charter"
    return "school"


def is_nyc(beds: str) -> bool:
    return beds[:1] == "3"


def norm_name(name: str) -> str:
    s = name.lower().replace("&", " and ")
    s = re.sub(r"\bp\.?\s?s\.?\b", "ps", s)
    s = re.sub(r"\bi\.?\s?s\.?\b", "is", s)
    s = re.sub(r"\bm\.?\s?s\.?\b", "ms", s)
    s = re.sub(r"\bj\.?\s?h\.?\s?s\.?\b", "jhs", s)
    s = re.sub(r"[^a-z0-9 ]", " ", s)
    s = re.sub(r"\b0+(\d)", r"\1", s)
    return " ".join(s.split())


def name_similarity(a: str, b: str) -> float:
    return difflib.SequenceMatcher(None, norm_name(a), norm_name(b)).ratio()


def _mdb_export(mdb: Path, table: str) -> list[dict[str, str]]:
    out = subprocess.run(
        ["mdb-export", str(mdb), table],
        check=True,
        capture_output=True,
    ).stdout.decode("utf-8", errors="replace")
    return list(csv.DictReader(io.StringIO(out)))


def _read_tables(
    payload: bytes, tables: list[str], tmp: Path
) -> dict[str, list[dict[str, str]]]:
    """Extract the .mdb member of a NYSED zip into `tmp` and export `tables`."""
    archive = tmp / "download.zip"
    archive.write_bytes(payload)
    with zipfile.ZipFile(archive) as zf:
        members = [n for n in zf.namelist() if n.lower().endswith(".mdb")]
        if len(members) != 1:
            raise RuntimeError(f"expected one .mdb in archive, found {members}")
        mdb = Path(zf.extract(members[0], tmp))
    archive.unlink()
    try:
        return {t: _mdb_export(mdb, t) for t in tables}
    finally:
        mdb.unlink()


def _clean(value: str | None) -> str:
    return re.sub(r"\s+", " ", (value or "").strip())


def build(
    fetch: Callable[[str], bytes],
    skeleton: list[tuple[str, str]],
    log: Callable[[str], None],
) -> Extract:
    """Fetch NYSED + LCGMS sources and build the three vendored tables.

    `skeleton` is `(dbn, name)` for every row of data/nyc/schools.csv.
    """
    if shutil.which("mdb-export") is None:
        raise RuntimeError(
            "mdb-export not found: install mdbtools (sudo apt-get install mdbtools)"
        )

    zip_hashes: dict[str, tuple[str, int]] = {}
    staff_by_year: dict[str, dict[str, dict[str, str]]] = {}

    with tempfile.TemporaryDirectory(prefix="gale-nysed-") as tmpdir:
        tmp = Path(tmpdir)
        for name, url in STUDED_ZIPS.items():
            log(f"Fetching {url} ...")
            payload = fetch(url)
            zip_hashes[name] = (hashlib.sha256(payload).hexdigest(), len(payload))
            staff = _read_tables(payload, ["Staff"], tmp)["Staff"]
            # STUDED_ZIPS is newest first: a year already taken from a newer
            # zip is skipped in older ones.
            fresh: dict[str, dict[str, dict[str, str]]] = {}
            for row in staff:
                year = row["YEAR"].strip()
                if year not in staff_by_year:
                    fresh.setdefault(year, {})[row["ENTITY_CD"].strip()] = row
            staff_by_year.update(fresh)

        log(f"Fetching {SRC_ZIP_URL} (about 400 MB) ...")
        payload = fetch(SRC_ZIP_URL)
        zip_hashes[SRC_ZIP_NAME] = (hashlib.sha256(payload).hexdigest(), len(payload))
        src = _read_tables(
            payload,
            [
                "Inexperienced Teachers and Principals",
                "Teachers Teaching Out of Certification",
            ],
            tmp,
        )
        del payload

    inexp = {
        r["ENTITY_CD"].strip(): r
        for r in src["Inexperienced Teachers and Principals"]
        if r["YEAR"].strip() == SNAPSHOT_YEAR
    }
    outcert = {
        r["ENTITY_CD"].strip(): r
        for r in src["Teachers Teaching Out of Certification"]
        if r["YEAR"].strip() == SNAPSHOT_YEAR
    }
    institution_ids = {
        beds: _clean(r.get("INSTITUTION_ID")) for beds, r in inexp.items()
    }

    # 2024-25 snapshot: every NYC entity in STUDED or SRC, plus statewide.
    snapshot = staff_by_year.get(SNAPSHOT_YEAR, {})
    staff_rows: list[tuple[object, ...]] = []
    for beds in sorted(set(snapshot) | set(inexp)):
        if not (is_nyc(beds) or beds == STATEWIDE_BEDS):
            continue
        st = snapshot.get(beds, {})
        ie = inexp.get(beds, {})
        oc = outcert.get(beds, {})
        name = _clean(st.get("SCHOOL_NAME") or ie.get("ENTITY_NAME"))
        staff_rows.append(
            (
                beds,
                institution_ids.get(beds, ""),
                name,
                beds_kind(beds),
                SNAPSHOT_YEAR,
                _clean(st.get("NUM_TEACH") or ie.get("NUM_TEACH")),
                _clean(st.get("PER_ATTEND")),
                _clean(st.get("PER_TURN_ALL")),
                _clean(st.get("PER_TURN_FIVE_YRS")),
                _clean(ie.get("PER_TEACH_INEXP")),
                _clean(oc.get("PER_OUT_CERT")),
            )
        )

    # Turnover trend: the only levels NYSED publishes turnover at for NYC DOE.
    trend_rows: list[tuple[object, ...]] = []
    for year in TREND_YEARS:
        for beds, row in sorted(staff_by_year.get(year, {}).items()):
            kind = beds_kind(beds)
            if not (kind == "state" or (is_nyc(beds) and kind == "district")):
                continue
            trend_rows.append(
                (
                    year,
                    beds,
                    _clean(row.get("SCHOOL_NAME")),
                    _clean(row.get("NUM_TEACH")),
                    _clean(row.get("PER_ATTEND")),
                    _clean(row.get("PER_TURN_ALL")),
                    _clean(row.get("PER_TURN_FIVE_YRS")),
                )
            )

    log(f"Fetching {NYC_LCGMS_URL} ...")
    lcgms_text = fetch(NYC_LCGMS_URL).decode("utf-8-sig")
    lcgms = {
        _clean(r.get("system_code")).upper(): _clean(r.get("beds"))
        for r in csv.DictReader(io.StringIO(lcgms_text))
        if _clean(r.get("system_code")) and re.fullmatch(r"\d{12}", _clean(r.get("beds")))
    }

    earlier_beds = {
        beds
        for year, rows in staff_by_year.items()
        if year != SNAPSHOT_YEAR
        for beds in rows
    }
    crosswalk_rows, stats = build_crosswalk(
        skeleton, lcgms, snapshot, inexp, institution_ids, earlier_beds
    )
    # NYSED schools with no skeleton DBN: how many first report after 2020-21.
    matched_beds = {r[1] for r in crosswalk_rows if str(r[3]).startswith("matched")}
    first_year: dict[str, str] = {}
    for year in sorted(staff_by_year):
        for beds in staff_by_year[year]:
            first_year.setdefault(beds, year)
    stats["nysed_unmatched_opened_after_2021"] = sum(
        1
        for r in staff_rows
        if r[3] in ("school", "charter")
        and r[0] not in matched_beds
        and first_year.get(str(r[0]), SNAPSHOT_YEAR) > "2021"
    )
    return Extract(staff_rows, trend_rows, crosswalk_rows, zip_hashes, stats)


def build_crosswalk(
    skeleton: list[tuple[str, str]],
    lcgms: dict[str, str],
    snapshot: dict[str, dict[str, str]],
    inexp: dict[str, dict[str, str]],
    institution_ids: dict[str, str],
    earlier_beds: set[str],
) -> tuple[list[tuple[object, ...]], dict[str, int]]:
    """One row per skeleton DBN: its BEDS code (from LCGMS) and match status.

    `status` is one of
      - `matched`              BEDS present in NYSED 2024-25 data, names agree
      - `matched_name_differs` present, but names disagree (renamed or reused DBN)
      - `not_in_nysed_2025`    BEDS known, but absent from 2024-25 (closed/merged)
      - `no_beds`              LCGMS has no school-level BEDS code for the DBN
    """
    nysed_names = {
        beds: _clean(r.get("SCHOOL_NAME")) for beds, r in snapshot.items()
    }
    for beds, r in inexp.items():
        nysed_names.setdefault(beds, _clean(r.get("ENTITY_NAME")))

    rows: list[tuple[object, ...]] = []
    stats = {
        "skeleton": len(skeleton),
        "matched": 0,
        "matched_name_differs": 0,
        "not_in_nysed_2025": 0,
        "no_beds": 0,
        "not_in_nysed_2025_charter": 0,
        "not_in_nysed_2025_seen_earlier": 0,
    }
    for dbn, skel_name in skeleton:
        beds = lcgms.get(dbn, "")
        # LCGMS gives some District 75 programs the district's own code.
        if beds and beds_kind(beds) not in ("school", "charter"):
            beds = ""
        if not beds:
            status, score, nysed_name = "no_beds", "", ""
        elif beds not in nysed_names:
            status, score, nysed_name = "not_in_nysed_2025", "", ""
        else:
            nysed_name = nysed_names[beds]
            sim = name_similarity(skel_name, nysed_name)
            score = f"{sim:.2f}"
            status = "matched" if sim >= NAME_AGREEMENT else "matched_name_differs"
        stats[status] += 1
        if status == "not_in_nysed_2025":
            stats["not_in_nysed_2025_charter"] += dbn.startswith("84")
            stats["not_in_nysed_2025_seen_earlier"] += beds in earlier_beds
        rows.append(
            (
                dbn,
                beds,
                institution_ids.get(beds, ""),
                status,
                nysed_name,
                score,
            )
        )

    matched_beds = {r[1] for r in rows if str(r[3]).startswith("matched")}
    nyc_schools_2025 = {
        b for b in nysed_names if is_nyc(b) and beds_kind(b) in ("school", "charter")
    }
    stats["nysed_nyc_schools_2025"] = len(nyc_schools_2025)
    stats["nysed_nyc_schools_2025_matched"] = len(nyc_schools_2025 & matched_beds)
    return rows, stats


def _pct(n: int, d: int) -> str:
    return f"{100 * n / d:.1f}%" if d else "n/a"


def sources_section(
    extract: Extract, retrieved_date: str, csv_hashes: dict[str, str]
) -> str:
    """Render the NYSED staffing/turnover section of data/SOURCES.md."""
    s = extract.stats
    z = extract.zip_hashes
    matched = s["matched"] + s["matched_name_differs"]
    trend = "\n".join(
        f"| {int(r[0]) - 1}-{r[0][2:]} | {r[3]} | {r[5]}% | {r[6]}% |"
        for r in extract.trend_rows
        if r[1] == STATEWIDE_BEDS
    )
    city = "\n".join(
        f"| {int(r[0]) - 1}-{r[0][2:]} | {r[3]} | {r[5]}% | {r[6]}% |"
        for r in extract.trend_rows
        if r[1] == "300000010000"
    )
    staff = extract.staff_rows
    charters_with_turnover = sum(1 for r in staff if r[3] == "charter" and r[7])
    doe_with_turnover = sum(1 for r in staff if r[3] == "school" and r[7])
    doe_with_inexp = sum(1 for r in staff if r[3] == "school" and r[9])
    doe_schools = sum(1 for r in staff if r[3] == "school")
    zips = "\n".join(
        f"  - `{url}` — {z[name][1]:,} bytes, SHA-256 `{z[name][0]}`"
        for name, url in [*STUDED_ZIPS.items(), (SRC_ZIP_NAME, SRC_ZIP_URL)]
    )
    return f"""## NYSED teacher staffing and turnover (`data/nysed/staff_nyc.csv`, `data/nysed/turnover_trend.csv`, `data/nysed/dbn_crosswalk.csv`)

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

- **Retrieved:** {retrieved_date}
- **Downloads** (read with `mdb-export` from mdbtools):
{zips}
  - NYC Open Data — *2019 - 2020 School Locations* (`{NYC_LCGMS_DATASET}`, LCGMS):
    `{NYC_LCGMS_URL}` (only `system_code` and `beds` are used)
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
- In the 2024-25 `Staff` table, **{doe_with_turnover} of {doe_schools} NYC DOE school
  rows have `PER_TURN_ALL`** (nor `PER_TURN_FIVE_YRS` or `PER_ATTEND`);
  {charters_with_turnover} NYC charter schools and all 34 NYC district-level rows
  do. The per-school web view (`studenteducator.php?instid=...`) shows the same
  gap. Every year from 2017-18 on has the same gap.
- The SRC (ESSA Report Card) 2024-25 zip is large ({z[SRC_ZIP_NAME][1] // 1_000_000} MB
  zipped, about 1.6 GB `.mdb`). Its `Inexperienced Teachers and Principals`
  and `Teachers Teaching Out of Certification` tables are school-level for DOE
  schools ({doe_with_inexp} of {doe_schools} have `PER_TEACH_INEXP`) and carry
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
{trend}

NYC DOE citywide (`300000010000`, NYC CHANCELLOR'S OFFICE):

| Year | Teachers | Turnover, all | Turnover, <5 yrs |
|------|---------:|--------------:|-----------------:|
{city}

### `data/nysed/staff_nyc.csv`

- **Rows:** {len(staff)} — **SHA-256:** `{csv_hashes["staff"]}`
- 2024-25 (`year` 2025), every NYC entity in STUDED `Staff` or SRC
  `Inexperienced Teachers and Principals`, plus the statewide row.
- Columns: `beds_cd, institution_id, name, kind` (`state`, `district`,
  `school` = DOE school, `charter`), `year, num_teach, per_teach_attend,
  per_turn_all, per_turn_five_yrs` (STUDED `Staff`), `per_teach_inexp` (SRC,
  under four years in position), `per_out_cert` (SRC). Empty = not reported.

### `data/nysed/turnover_trend.csv`

- **Rows:** {len(extract.trend_rows)} — **SHA-256:** `{csv_hashes["trend"]}`
- The statewide row and the 34 NYC district-level rows (citywide, 32 community
  school districts, District 75) for 2017-18 to 2024-25 (`year` 2018–2025).
- Columns: `year, beds_cd, name, num_teach, per_teach_attend, per_turn_all,
  per_turn_five_yrs`.

### `data/nysed/dbn_crosswalk.csv`

- **Rows:** {s["skeleton"]} (one per DBN in `data/nyc/schools.csv`) —
  **SHA-256:** `{csv_hashes["crosswalk"]}`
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
- **Match rate: {matched} of {s["skeleton"]} NYC schools
  ({_pct(matched, s["skeleton"])})** have a BEDS code present in NYSED 2024-25 data.
  Of these, {s["matched_name_differs"]} have `status = matched_name_differs`
  (similarity < {NAME_AGREEMENT}): most are renamings, but some DBNs were **reused** for a different school after a
  closure (e.g. `02M655`, `08X424`, `30Q555`), so treat these as suspect.
  In the other direction, {s["nysed_nyc_schools_2025_matched"]} of
  {s["nysed_nyc_schools_2025"]} NYSED 2024-25 NYC school and charter entities
  ({_pct(s["nysed_nyc_schools_2025_matched"], s["nysed_nyc_schools_2025"])}) map to a skeleton DBN; of the rest,
  {s["nysed_unmatched_opened_after_2021"]} first report in 2021-22 or later (opened after the skeleton's
  vintage).
- **Unmatched causes:**
  - `not_in_nysed_2025` ({s["not_in_nysed_2025"]}): BEDS known, but the school is absent from
    2024-25 NYSED data; {s["not_in_nysed_2025_seen_earlier"]} of them report in an earlier STUDED year
    (2017-18 to 2023-24) and then stop, i.e. closed or merged
    ({s["not_in_nysed_2025_charter"]} are charters).
  - `no_beds` ({s["no_beds"]}): no school-level BEDS code. These are stand-alone Pre-K
    centers (NYSED does not report them as schools), the District 79
    alternative programs (not separate NYSED entities under District 79 codes;
    Judith S. Kaye School, `79M331`, reports under a District 4 code,
    `310400010310`), and one District 75 program (`75M501`) whose LCGMS
    code is the D75 district itself.
- **Does it support validation?** The crosswalk does, for the
  {s["nysed_nyc_schools_2025_matched"]} matched schools and for every SRC school-level measure. Turnover
  does not, at school level: only matched **charter** schools carry NYSED
  turnover. School risk can be checked against district turnover (33 units),
  charter turnover, or the SRC share of inexperienced teachers as a proxy for
  churn. None of these measures transfers between DOE schools.
"""
