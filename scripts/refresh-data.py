#!/usr/bin/env python3
"""Fetch, trim, and vendor public NYC DOE school data and NYSED certificate titles.

Run via `make refresh-data`. Tests never execute this script; they read the
committed CSVs under `data/` via `include_str!`.

Outputs:
  - data/nyc/schools.csv   (dbn,name,district,borough,band)
  - data/nysed/titles.csv  (code,title,grade_span,area)
  - data/nysed/staff_nyc.csv, turnover_trend.csv, dbn_crosswalk.csv
                           (NYSED staffing/turnover; see nysed_staff.py,
                            needs `mdb-export` from mdbtools)
  - data/SOURCES.md        (URLs, retrieval date, SHA-256 checksums, terms)
"""

from __future__ import annotations

import csv
import datetime
import hashlib
import html as htmllib
import io
import re
import ssl
import sys
import urllib.error
import urllib.request
from html.parser import HTMLParser
from pathlib import Path

import nysed_staff

ROOT = Path(__file__).resolve().parent.parent
SCHOOLS_CSV = ROOT / "data" / "nyc" / "schools.csv"
TITLES_CSV = ROOT / "data" / "nysed" / "titles.csv"
SOURCES_MD = ROOT / "data" / "SOURCES.md"
STAFF_CSV = ROOT / "data" / "nysed" / "staff_nyc.csv"
TREND_CSV = ROOT / "data" / "nysed" / "turnover_trend.csv"
CROSSWALK_CSV = ROOT / "data" / "nysed" / "dbn_crosswalk.csv"

USER_AGENT = "gale-refresh-data/0.1 (+https://github.com/krondor-corp/gale)"

# NYC Open Data (Socrata)
NYC_LOCATIONS_DATASET = "a3nt-yts4"
NYC_LOCATIONS_URL = (
    f"https://data.cityofnewyork.us/resource/{NYC_LOCATIONS_DATASET}.csv?$limit=50000"
)
NYC_DEMO_DATASET = "vmmu-wj3w"
NYC_DEMO_URL = (
    f"https://data.cityofnewyork.us/resource/{NYC_DEMO_DATASET}.csv?$limit=50000"
)

# NYSED Office of Teaching Initiatives
NYSED_CODES_URL = (
    "https://www.nysed.gov/teaching-initiatives/certificate-titles-and-codes"
)
# https://www.highered.nysed.gov/tcert/certificate/classroomtitles.html now
# 301-redirects to https://www.nysed.gov/teaching-initiatives; its replacement
# chart of active classroom teaching titles lives at classroom-chart-titles.
NYSED_CHART_URL = "https://www.nysed.gov/teaching-initiatives/classroom-chart-titles"
NYSED_LEGACY_CHART_URL = (
    "https://www.highered.nysed.gov/tcert/certificate/classroomtitles.html"
)
# www.nysed.gov omits its intermediate CA certificate from the TLS handshake.
# GlobalSign publishes the intermediate at the leaf certificate's AIA URL; we
# load it alongside the system root store so TLS verification stays enabled.
GLOBALSIGN_INTERMEDIATE_AIA_URL = (
    "http://secure.globalsign.com/cacert/gsgccr46ovtlsca2025.crt"
)

BORO_NUM_TO_CODE = {
    "1": "M",
    "2": "X",
    "3": "K",
    "4": "Q",
    "5": "R",
}

LOWER_ELEM_GRADES = (
    "grade_3k_pk_half_day_full",
    "grade_k",
    "grade_1",
    "grade_2",
    "grade_3",
    "grade_4",
)
MID_GRADES = ("grade_6", "grade_7", "grade_8")
HIGH_GRADES = ("grade_9", "grade_10", "grade_11", "grade_12")

# Active CTE 7-12 titles whose NYSED codes live outside the 8xxx range.
EXTRA_CTE_7_12_CODES = {
    "0074",  # Avionics 7-12
    "0116",  # Physical Therapy Aid 7-12
    "0140",  # Teacher Education and Training 7-12
    "0146",  # Legal Services 7-12
    "0252",  # Sterile Processing 7-12
    "0253",  # Professional Diving 7-12
    "9085",  # Hospitality & Tourism 7-12
}


def fetch_bytes(url: str, *, allow_aia_intermediate: bool = False) -> bytes:
    """Download URL with TLS verification enabled."""
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    ctx = ssl.create_default_context()
    try:
        with urllib.request.urlopen(req, context=ctx, timeout=60) as resp:
            return resp.read()
    except urllib.error.URLError as err:
        if not allow_aia_intermediate or not isinstance(
            err.reason, ssl.SSLCertVerificationError
        ):
            raise
        # Server omitted intermediate cert; load the CA's AIA intermediate into
        # the default trust store rather than disabling certificate verification.
        aia_req = urllib.request.Request(
            GLOBALSIGN_INTERMEDIATE_AIA_URL, headers={"User-Agent": USER_AGENT}
        )
        with urllib.request.urlopen(aia_req, timeout=30) as aia_resp:
            der_bytes = aia_resp.read()
        ctx.load_verify_locations(cadata=ssl.DER_cert_to_PEM_cert(der_bytes))
        with urllib.request.urlopen(req, context=ctx, timeout=60) as resp:
            return resp.read()


def derive_band(demo_row: dict[str, str]) -> str | None:
    """Derive school band from nonzero grade_* enrollment columns."""

    def nonzero(col: str) -> bool:
        raw = (demo_row.get(col) or "").strip()
        try:
            return int(raw) > 0
        except ValueError:
            return False

    has_lower_elem = any(nonzero(c) for c in LOWER_ELEM_GRADES)
    has_grade_5 = nonzero("grade_5")
    has_mid = any(nonzero(c) for c in MID_GRADES)
    has_high = any(nonzero(c) for c in HIGH_GRADES)

    if has_lower_elem and has_high:
        return "k12"
    if has_lower_elem and has_mid:
        return "k8"
    if has_lower_elem or (has_grade_5 and not has_mid and not has_high):
        return "elementary"
    if has_mid and has_high:
        return "6-12"
    if has_mid:
        return "middle"
    if has_high:
        return "high"
    return None


def parse_point(geom: str) -> tuple[float, float] | None:
    """Parse a Socrata `POINT (lon lat)` geometry into `(lat, lon)`."""
    m = re.match(r"\s*POINT\s*\(\s*(-?[0-9.]+)\s+(-?[0-9.]+)\s*\)", geom or "")
    if not m:
        return None
    return float(m.group(2)), float(m.group(1))


def parse_need_index(raw: str) -> float | None:
    """Parse the Economic Need Index (`"88.2%"`, `"Above 95%"`) into a 0-1 fraction."""
    m = re.search(r"([0-9]+(?:\.[0-9]+)?)\s*%", raw or "")
    if not m:
        return None
    return min(float(m.group(1)) / 100.0, 1.0)


def in_nyc(lat: float, lon: float) -> bool:
    """True if `(lat, lon)` falls inside a bounding box around the five boroughs."""
    return 40.45 <= lat <= 40.95 and -74.30 <= lon <= -73.65


SchoolRow = tuple[str, str, int, str, str, str, str, int, str]


def build_schools() -> list[SchoolRow]:
    """Fetch and join NYC School Point Locations with Demographic Snapshot."""
    print(f"Fetching {NYC_LOCATIONS_URL} ...", file=sys.stderr)
    loc_text = fetch_bytes(NYC_LOCATIONS_URL).decode("utf-8-sig")
    print(f"Fetching {NYC_DEMO_URL} ...", file=sys.stderr)
    demo_text = fetch_bytes(NYC_DEMO_URL).decode("utf-8-sig")

    # Deduplicate locations on DBN (ats_code); multi-site schools repeat the same
    # name, district, and borough across annex rows.
    locations: dict[str, dict[str, str]] = {}
    for row in csv.DictReader(io.StringIO(loc_text)):
        dbn = (row.get("ats_code") or "").strip().upper()
        if dbn and dbn not in locations:
            locations[dbn] = row

    # Keep the latest school-year snapshot per DBN (almost all are 2020-21).
    latest_demo: dict[str, dict[str, str]] = {}
    for row in csv.DictReader(io.StringIO(demo_text)):
        dbn = (row.get("dbn") or "").strip().upper()
        year = (row.get("year") or "").strip()
        if not dbn:
            continue
        if dbn not in latest_demo or year > (latest_demo[dbn].get("year") or ""):
            latest_demo[dbn] = row

    pending: list[tuple[str, str, int, str, str, tuple[float, float] | None, int, str]] = []
    for dbn in sorted(set(locations) & set(latest_demo)):
        loc = locations[dbn]
        demo = latest_demo[dbn]

        name = re.sub(r"\s+", " ", (loc.get("loc_name") or "").strip())
        if not name:
            continue

        # Administrative district matches the DBN prefix (1-32, 75, 79, 84) and
        # avoids geodistric=0 for out-of-city District 75 sites.
        raw_district = (loc.get("adimindist") or "").strip()
        district = int(raw_district) if raw_district.isdigit() else int(dbn[:2])

        # Prefer boronum (1-5); fall back to the DBN borough letter for sites
        # located outside the five boroughs (e.g. 75Q256 in Syosset, boronum=7).
        borough = BORO_NUM_TO_CODE.get((loc.get("boronum") or "").strip())
        if borough is None and len(dbn) >= 3 and dbn[2] in "MXKQR":
            borough = dbn[2]
        if borough is None:
            continue

        band = derive_band(demo)
        if band is None:
            continue

        point = parse_point(loc.get("the_geom") or "")
        if point is not None and not in_nyc(*point):
            point = None  # out-of-city or bad geocode; filled from the district below

        raw_enrolment = (demo.get("total_enrollment") or "").strip()
        enrolment = int(raw_enrolment) if raw_enrolment.isdigit() else 0

        need_index = parse_need_index(demo.get("economic_need_index") or "")
        need = f"{need_index:.3f}" if need_index is not None else ""

        pending.append((dbn, name, district, borough, band, point, enrolment, need))

    # Schools without a usable point (e.g. 75Q256, whose geocode is -90,-142)
    # take the centroid of the geocoded schools in their district.
    by_district: dict[int, list[tuple[float, float]]] = {}
    for _, _, district, _, _, point, _, _ in pending:
        if point is not None:
            by_district.setdefault(district, []).append(point)

    rows: list[SchoolRow] = []
    for dbn, name, district, borough, band, point, enrolment, need in pending:
        if point is None:
            pts = by_district.get(district)
            if not pts:
                continue
            point = (
                sum(p[0] for p in pts) / len(pts),
                sum(p[1] for p in pts) / len(pts),
            )
        lat, lon = point
        rows.append(
            (dbn, name, district, borough, band, f"{lat:.5f}", f"{lon:.5f}", enrolment, need)
        )

    return rows


class _CodesTableParser(HTMLParser):
    """Extract (title, code) pairs from NYSED's Certificate Titles and Codes tables."""

    def __init__(self) -> None:
        super().__init__()
        self._in_table = False
        self._in_row = False
        self._in_cell = False
        self._cur_row: list[str] = []
        self._cur_cell: list[str] = []
        self.rows: list[tuple[str, str]] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag == "table":
            self._in_table = True
        elif tag == "tr" and self._in_table:
            self._in_row = True
            self._cur_row = []
        elif tag in ("td", "th") and self._in_row:
            self._in_cell = True
            self._cur_cell = []

    def handle_endtag(self, tag: str) -> None:
        if tag == "table":
            self._in_table = False
        elif tag == "tr" and self._in_row:
            self._in_row = False
            if len(self._cur_row) == 2 and self._cur_row[0] and self._cur_row[1]:
                self.rows.append((self._cur_row[0], self._cur_row[1]))
        elif tag in ("td", "th") and self._in_cell:
            self._in_cell = False
            text = re.sub(r"\s+", " ", "".join(self._cur_cell)).strip()
            self._cur_row.append(text)

    def handle_data(self, data: str) -> None:
        if self._in_cell:
            self._cur_cell.append(data)


def _norm_title(title: str) -> str:
    s = title.lower()
    s = s.replace("\u2013", "-").replace("\u2014", "-")
    s = s.replace("theater", "theatre")
    s = re.sub(r"\bext\b\.?", "extension", s)
    s = re.sub(r"\s*-\s*", "-", s)
    s = re.sub(r"[(),]", " ", s)
    s = re.sub(r"\s+", " ", s).strip()
    return s


def _extract_grade_span(title: str) -> str:
    tl = title.lower()
    if "all grades" in tl:
        return "all"
    if re.search(r"birth\s*-\s*grade\s*2", tl):
        return "birth-2"
    if re.search(r"birth\s*-\s*grade\s*6", tl):
        return "birth-6"
    m = re.search(r"(?:grades?\s+)?(\d{1,2}\s*-\s*\d{1,2})", tl)
    if m:
        return re.sub(r"\s+", "", m.group(1))
    return "all"


def _classify_area(title: str, *, is_cte: bool = False) -> str:
    tl = title.lower()
    if "bilingual" in tl:
        return "bilingual_ext"
    if "speakers of other languages" in tl or "tesol" in tl:
        return "tesol"
    if any(
        kw in tl
        for kw in (
            "students with disabilities",
            "blind and visually",
            "deaf and hard",
            "speech and language disabilities",
        )
    ):
        return "swd"
    if "childhood" in tl:
        return "childhood"
    if any(kw in tl for kw in ("english language arts", "english ", "literacy")):
        return "ela"
    if "mathematics" in tl:
        return "math"
    if any(
        kw in tl
        for kw in (
            "biology",
            "chemistry",
            "earth science",
            "physics",
            "general science",
        )
    ):
        return "science"
    if "social studies" in tl:
        return "social_studies"
    if any(kw in tl for kw in ("visual arts", "music", "dance", "theater", "theatre")):
        return "arts"
    if any(kw in tl for kw in ("physical education", "health education")):
        return "pe"
    if is_cte or any(
        kw in tl
        for kw in (
            "agriculture",
            "business and marketing",
            "family and consumer",
            "technology education",
            "work-based learning",
        )
    ):
        return "cte"
    return "other"


def build_titles() -> list[tuple[str, str, str, str]]:
    """Fetch NYSED certificate codes and classroom chart, returning classroom titles."""
    print(f"Fetching {NYSED_CODES_URL} ...", file=sys.stderr)
    codes_html = fetch_bytes(NYSED_CODES_URL, allow_aia_intermediate=True).decode(
        "utf-8", errors="replace"
    )
    print(f"Fetching {NYSED_CHART_URL} ...", file=sys.stderr)
    chart_html = fetch_bytes(NYSED_CHART_URL, allow_aia_intermediate=True).decode(
        "utf-8", errors="replace"
    )

    parser = _CodesTableParser()
    parser.feed(codes_html)
    code_rows = parser.rows

    by_norm: dict[str, list[tuple[str, str]]] = {}
    for raw_title, code in code_rows:
        if "no longer available" in raw_title.lower():
            continue
        by_norm.setdefault(_norm_title(raw_title), []).append((raw_title, code))

    def lookup_code(chart_title: str) -> str | None:
        # On the code table, Students with Disabilities (grades 7-12) is listed
        # as "Students With Disabilities - Grades 7-12 - Generalist" (0086).
        if _norm_title(chart_title) == _norm_title(
            "Students with Disabilities (grades 7-12)"
        ):
            for _, code in code_rows:
                if code == "0086":
                    return code
        candidates = [
            _norm_title(chart_title),
            _norm_title(re.sub(r"\(all grades\)", "", chart_title, flags=re.I)),
            _norm_title(
                re.sub(r"\(grades?\s+([^)]+)\)", r"\1", chart_title, flags=re.I)
            ),
            _norm_title(re.sub(r"\s+extension$", "", chart_title, flags=re.I)),
            _norm_title(
                re.sub(
                    r"\(grades?\s+([^)]+)\)",
                    r"grades \1",
                    re.sub(r"\s+extension$", "", chart_title, flags=re.I),
                    flags=re.I,
                )
            ),
        ]
        for cand in candidates:
            hits = by_norm.get(cand)
            if hits:
                return hits[0][1]
        return None

    sections = re.findall(
        r'field--name-field-accordian-title.*?<div class="field__item even">(.*?)</div>'
        r'.*?field--name-field-accordion-content-body.*?<div class="field__item even">'
        r"(.*?)</div></div></div>",
        chart_html,
        re.S,
    )

    # code -> (code, title, grade_span, area)
    results: dict[str, tuple[str, str, str, str]] = {}

    for raw_sec_title, raw_sec_body in sections:
        sec_title = htmllib.unescape(re.sub(r"<[^>]+>", "", raw_sec_title)).strip()
        body = re.sub(r"<br\s*/?>", "\n", raw_sec_body)
        body = re.sub(r"</p>", "\n", body)
        body = htmllib.unescape(re.sub(r"<[^>]+>", "", body))
        lines = [re.sub(r"\s+", " ", line).strip() for line in body.splitlines()]
        lines = [line for line in lines if line and not line.startswith("Select ")]

        if sec_title in (
            "Classroom Teaching Certificate Titles",
            "Grade Level/Subject Extension Titles",
        ):
            for title in lines:
                code = lookup_code(title)
                if code and code not in results:
                    clean_title = title.replace("\u2013", "-").replace("\u2014", "-")
                    results[code] = (
                        code,
                        clean_title,
                        _extract_grade_span(clean_title),
                        _classify_area(clean_title),
                    )
        elif sec_title == "Foreign Language Extension Titles":
            # World-language classroom titles (Grades 5-9 and 7-12)
            langs = [
                line for line in lines if not line.lower().startswith("students with")
            ]
            for lang in langs:
                for suffix in (" 7-12", " (Grades 5-9)", ""):
                    hits = by_norm.get(_norm_title(lang + suffix))
                    if hits:
                        raw_title, code = hits[0]
                        if code not in results:
                            results[code] = (
                                code,
                                raw_title,
                                _extract_grade_span(raw_title),
                                "other",
                            )

    # Add active CTE 7-12 classroom titles from the NYSED code table.
    for raw_title, code in code_rows:
        if code in results:
            continue
        if re.search(r"\b7-12\b", raw_title) and (
            code.startswith("8") or code in EXTRA_CTE_7_12_CODES
        ):
            results[code] = (
                code,
                raw_title,
                "7-12",
                "cte",
            )

    return sorted(results.values(), key=lambda r: r[0])


def write_csv(path: Path, header: list[str], rows: list[tuple[object, ...]]) -> str:
    """Write deterministic LF-terminated CSV and return its SHA-256 hex digest."""
    path.parent.mkdir(parents=True, exist_ok=True)
    buf = io.StringIO()
    writer = csv.writer(buf, lineterminator="\n")
    writer.writerow(header)
    for row in rows:
        writer.writerow(row)
    payload = buf.getvalue().encode("utf-8")
    path.write_bytes(payload)
    return hashlib.sha256(payload).hexdigest()


def write_sources_md(
    retrieved_date: str,
    schools_sha: str,
    schools_count: int,
    titles_sha: str,
    titles_count: int,
    nysed_section: str,
) -> None:
    content = f"""# Vendored Data Sources

The CSV files under `data/` are vendored from public New York City and New York
State datasets so `gale` builds and tests offline without hitting the network.
Run `make refresh-data` (`scripts/refresh-data.py`) to re-fetch and rebuild them.

> **Vintage note:** The NYC school skeleton (`data/nyc/schools.csv`) is
> **2019–2021 vintage** (2019–2020 point locations joined to the 2020–2021
> demographic snapshot). It is intended to look plausible for seeding and
> simulation, not to serve as a current directory of open NYC DOE schools.

## `data/nyc/schools.csv`

- **Rows:** {schools_count}
- **Retrieved:** {retrieved_date}
- **SHA-256:** `{schools_sha}`
- **Sources:**
  - NYC Open Data — *2019 - 2020 School Point Locations* (`{NYC_LOCATIONS_DATASET}`):
    `{NYC_LOCATIONS_URL}`
  - NYC Open Data — *2020-2021 Demographic Snapshot School* (`{NYC_DEMO_DATASET}`):
    `{NYC_DEMO_URL}`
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

- **Rows:** {titles_count}
- **Retrieved:** {retrieved_date}
- **SHA-256:** `{titles_sha}`
- **Sources:**
  - NYSED Office of Teaching Initiatives — *Certificate Titles and Codes*:
    `{NYSED_CODES_URL}`
  - NYSED Office of Teaching Initiatives — *Classroom Teacher Chart of Titles*:
    `{NYSED_CHART_URL}`
    (current replacement for `{NYSED_LEGACY_CHART_URL}`, which now 301-redirects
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

{nysed_section}

## `site/src/nyc-boroughs.json`

- **What:** outlines of the five boroughs, for the map on the site's "Try it" page. Nothing in the engine reads it.
- **Source:** NYC Open Data, *Borough Boundaries*: `https://data.cityofnewyork.us/resource/gthc-hcne.geojson`
- **Retrieved:** 2027-01-01
- **Transformations** (`scripts/borough_outlines.py`, run by hand with `uv run --no-project scripts/borough_outlines.py`): islets whose bounding box is under 0.012° are dropped, each ring is simplified (Douglas-Peucker, 0.0006°) and coordinates are rounded to four decimals.
"""
    SOURCES_MD.write_text(content, encoding="utf-8")


def main() -> None:
    retrieved_date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")

    schools = build_schools()
    schools_sha = write_csv(
        SCHOOLS_CSV,
        ["dbn", "name", "district", "borough", "band", "lat", "lon", "enrolment", "need_index"],
        schools,
    )
    print(
        f"Wrote {len(schools)} rows to {SCHOOLS_CSV.relative_to(ROOT)} (sha256={schools_sha})",
        file=sys.stderr,
    )

    titles = build_titles()
    titles_sha = write_csv(
        TITLES_CSV,
        ["code", "title", "grade_span", "area"],
        titles,
    )
    print(
        f"Wrote {len(titles)} rows to {TITLES_CSV.relative_to(ROOT)} (sha256={titles_sha})",
        file=sys.stderr,
    )

    staffing = nysed_staff.build(
        fetch_bytes,
        [(row[0], row[1]) for row in schools],
        lambda msg: print(msg, file=sys.stderr),
    )
    csv_hashes = {
        "staff": write_csv(
            STAFF_CSV,
            [
                "beds_cd",
                "institution_id",
                "name",
                "kind",
                "year",
                "num_teach",
                "per_teach_attend",
                "per_turn_all",
                "per_turn_five_yrs",
                "per_teach_inexp",
                "per_out_cert",
            ],
            staffing.staff_rows,
        ),
        "trend": write_csv(
            TREND_CSV,
            [
                "year",
                "beds_cd",
                "name",
                "num_teach",
                "per_teach_attend",
                "per_turn_all",
                "per_turn_five_yrs",
            ],
            staffing.trend_rows,
        ),
        "crosswalk": write_csv(
            CROSSWALK_CSV,
            [
                "dbn",
                "beds_cd",
                "institution_id",
                "status",
                "nysed_name",
                "name_similarity",
            ],
            staffing.crosswalk_rows,
        ),
    }
    for path in (STAFF_CSV, TREND_CSV, CROSSWALK_CSV):
        print(f"Wrote {path.relative_to(ROOT)}", file=sys.stderr)

    write_sources_md(
        retrieved_date=retrieved_date,
        schools_sha=schools_sha,
        schools_count=len(schools),
        titles_sha=titles_sha,
        titles_count=len(titles),
        nysed_section=nysed_staff.sources_section(
            staffing, retrieved_date, csv_hashes
        ),
    )
    print(f"Wrote {SOURCES_MD.relative_to(ROOT)}", file=sys.stderr)


if __name__ == "__main__":
    main()
