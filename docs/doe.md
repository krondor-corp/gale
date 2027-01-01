# NYC DOE Teacher Hiring Domain (`gale-doe`)

`gale-doe` gives the generic trait graph in `gale-store` a typed vocabulary for
New York City Department of Education (NYCPS / NYC DOE) teacher hiring, along
with data-driven hard eligibility rules that preference lists are built on.

## Model Overview

### 1. Applicants (`applicant.rs`, `credentials/`)

Every candidate or employee in the hiring pool is modeled as an `Applicant` with:

- **NYSED certificates (`Certificate`):** Official 4-digit NYSED title code
  (matching `data/nysed/titles.csv`), title, type (`Initial`, `Professional`,
  `Transitional`, `Internship`, `Permanent`, `Supplementary`), `issued_on`,
  optional `expires_on`, and `active` flag.
- **NYSED extensions (`Extension`):** Bilingual Education Extension (`7093`,
  with optional target language), Gifted Education Extension (`9170`),
  subject-area extensions (e.g. `0104` SWD–Mathematics 7–12 Extension), and
  grade-level extensions (e.g. `5131` Mathematics 5–6 Extension).
- **DOE license areas (`DoeLicense`):** NYC DOE license area(s) held by the
  applicant, whether they hold an active appointment (`appointed`), and optional
  `appointed_on` date.
- **Tenure area and seniority (`TenureArea`, `Seniority`):** In NYC DOE, tenure
  is conferred within a license area and seniority for excessing is calculated
  **citywide within that license area** (UFT Contract Article 17B), not per
  building.
- **Hiring pathway status (`ApplicantStatus`):**
  - `NewHire` — external candidate (TeachNYC, NYC Teaching Fellows, student
    teacher).
  - `CurrentDoe { current_school, principal_release }` — currently appointed
    DOE teacher seeking an Open Market Transfer (or an administrative transfer
    with a principal release outside the Open Market window).
  - `ExcessedAtr { former_school }` — excessed teacher / Absent Teacher Reserve
    (UFT Article 17B); retains pay, benefits, and citywide seniority, and is
    not gated by the Open Market closing date.
  - `Returning { resigned_on }` — former DOE teacher returning via Withdrawal
    of Resignation (returning within five years preserves eligibility for
    tenure reinstatement).
- **Fingerprint / background clearance (`ClearanceStatus`):**
  `NotStarted`, `Pending`, `Cleared`, `Flagged`, `Revoked` (reflecting the DOE
  PETS nomination → IdentoGO fingerprinting → OPI investigation pipeline).
- **Languages, geographic willingness, experience, and free-text statements:**
  spoken/instructional `Language`s, `willing_boroughs`, `willing_districts`,
  `years_experience`, `experienced_bands`, weighted `ApplicantPreference`s, and
  `FreeTextStatement`s (`TeachingPhilosophy`, `Bio`, `Specialties`, `Other`)
  preserved for the future semantic layer.

### 2. Employers: Schools and Vacancies (`employer.rs`)

- **Schools (`SchoolProfile`):** Hydratable directly from vendored
  `data/nyc/schools.csv` via `SchoolProfile::from_catalog(&School)`. Carries a
  validated 6-character `SchoolDbn` (`DD` + borough `M|X|K|Q|R` + `NNN`),
  `DistrictNumber` (`1..=32`, `75` citywide special education, `79`
  alternative, `84` charter sector), `Borough`, `SchoolBand`, `SchoolType`
  (`Traditional`, `District75`, `TransferHigh`, `DualLanguage`, `Specialized`,
  `Cte`, `Alternative`), `hard_to_staff` flag (e.g. Bronx Plan / Title I
  hard-to-staff designation), and school-level `shortage_areas`.
- **Vacancies (`Vacancy`):** **Vacancies are what the matching engine actually
  matches; the school is the party that ranks.** Each vacancy carries:
  - `id: VacancyId` and `school_dbn: SchoolDbn`
  - `license_area: LicenseArea` (e.g. `swd_7_12`, `math_7_12`, `childhood_1_6`, `esol`)
  - `setting: InstructionalSetting` (`GeneralEd`, `Ict`, `SelfContained`)
  - `subject: Subject` and inclusive `grade_band: GradeSpan`
  - `bilingual_language: Option<Language>`
  - `seats: u16` (capacity for many-to-one deferred acceptance)
  - `posting_window: DateWindow` and optional `open_market_window: Option<DateWindow>`
  - `preferred_traits: Vec<WeightedTrait<SchoolPreference>>`
  - optional `description: Option<String>` (free text for the semantic layer)

### 3. Preferences on Each Side (`preferences.rs`)

Soft preferences are represented as `WeightedTrait<T>` (finite, non-negative
`f64` weight):

- **`SchoolPreference`:** `GradeBandExperience { band, min_years }`,
  `BilingualExtension { language }`, `ShortageArea { area }`,
  `MinimumSeniority { min_years }`, `LanguageFluency { language }`,
  `GiftedExtension`, `PriorDoeService`.
- **`ApplicantPreference`:** `Borough`, `District`, `MaxCommuteMinutes`,
  `GradeBand`, `SchoolType`, `HardToStaff`, `InstructionalSetting`.

---

## Hard Eligibility Rules (`eligibility/`)

`gale_doe::eligible(applicant, vacancy, as_of) -> Result<(), Vec<Reason>>`
evaluates all hard legal and contractual gates on calendar date `as_of` and
returns **every** violation rather than stopping at the first:

1. **Open seats:** `vacancy.seats > 0`.
2. **Posting window:** `as_of` falls inside `vacancy.posting_window` (inclusive).
3. **OPI / PETS fingerprint clearance:** `applicant.clearance == ClearanceStatus::Cleared`.
4. **Open Market Transfer window (UFT Article 18):** If `applicant.status` is
   `CurrentDoe { principal_release: false, .. }`, `as_of` must fall within the
   vacancy's `open_market_window` (defaulting to **April 15 – August 7** of
   `as_of.year()`). `CurrentDoe { principal_release: true, .. }`, `ExcessedAtr`,
   `NewHire`, and `Returning` applicants are not blocked by the transfer window.
5. **Data-driven certificate / license and grade-span check (`data/doe/license_rules.csv`):**
   Rules are loaded from `data/doe/license_rules.csv` (not encoded as match
   arms). Every `cert_code` and `required_companion_code` in the table is
   verified by unit tests against the official 4-digit codes in
   `data/nysed/titles.csv`.
   - Rules matching `(vacancy.license_area, vacancy.setting)` are selected. If
     any matching rule specifies `subject == Some(vacancy.subject)` (such as
     grades 7–12 self-contained special classes in core subjects), those
     subject-specific rules apply; otherwise `subject = any` rules apply.
   - An applicant passes if they hold a certificate (and required companion
     certificate or extension, if any) that is **active and valid on `as_of`**
     (`issued_on <= as_of`, `expires_on.is_none_or(|e| as_of <= e)`) and whose
     `effective_grade_span` covers every grade in `vacancy.grade_band`.
   - Key NYSED / NYC DOE distinctions captured in the table:
     - **ICT vs. Self-Contained vs. General Ed (Grades 7–12):** An `0086`
       (*Students with Disabilities (grades 7–12)*) or `0254` (*Students with
       Disabilities (all grades)*) certificate qualifies for a `swd_7_12` **ICT**
       Math seat without a content extension (the general-ed co-teacher holds
       the Math certificate), does **not** qualify for a general-ed `math_7_12`
       seat, and for a `swd_7_12` **self-contained** Math seat requires a
       companion subject extension (`0104` SWD–Math 7–12 Extension) or content
       certificate (`5130` Math 7–12), reflecting NYSED's July 1, 2021
       special-class content certification rules.
     - **Kindergarten vs. Grades 1–6:** Childhood Education `3014` covers grades
       `1–6` (not Kindergarten); Early Childhood `3013` covers `birth–2`
       (including Pre-K and Kindergarten).
     - **Grade-level extensions:** E.g., Mathematics 7–12 (`5130`) paired with
       Mathematics 5–6 Extension (`5131`) widens effective coverage to `5–12`,
       covering grades `6–8` middle-school vacancies.
6. **Bilingual requirement:** When `vacancy.bilingual_language` is `Some(lang)`,
   the applicant must hold a valid NYSED Bilingual Education Extension (`7093`)
   on `as_of` **and** have proficiency in `lang` (either in `applicant.languages`
   or on the valid `7093` extension). Holding ESOL (`7080`) alone does not
   satisfy a bilingual vacancy.

---

## Graph Schema Validation (`--schema doe`)

Passing `--schema doe` to `gale ingest` enforces the typed DOE vocabulary
(`gale_doe::DoeSchema`, implementing `gale_store::IngestValidator`) atomically
inside the ingest transaction. Any violation reports the 1-based line number
and rolls back the entire batch.

### Allowed Node Kinds (`DoeNodeKind`)

`applicant`, `school`, `vacancy`, `certificate`, `extension`, `license_area`,
`tenure_area`, `district`, `borough`, `language`, `school_type`, `grade_band`,
`subject`.

### Allowed Relations (`DoeRelation`)

| Relation | Allowed `src` → `dst` kinds |
|----------|-----------------------------|
| `holds_certificate` | `applicant` → `certificate` |
| `holds_extension` | `applicant` → `extension` |
| `holds_license` | `applicant` → `license_area` |
| `in_tenure_area` | `applicant` → `tenure_area` |
| `speaks` | `applicant` → `language` |
| `willing_in` | `applicant` → `borough \| district` |
| `employed_at` | `applicant` → `school` |
| `experienced_in` | `applicant` → `grade_band \| subject` |
| `located_in` | `school` → `district \| borough` |
| `has_school_type` | `school` → `school_type` |
| `serves_grade_band` | `school` → `grade_band` |
| `has_shortage_area` | `school` → `license_area` |
| `has_vacancy` | `school` → `vacancy` |
| `requires_license` | `vacancy` → `license_area` |
| `requires_extension` | `vacancy` → `extension` |
| `requires_language` | `vacancy` → `language` |
| `for_subject` | `vacancy` → `subject` |
| `for_grade_band` | `vacancy` → `grade_band` |
| `prefers` | `applicant` → `school \| vacancy \| borough \| district \| grade_band \| school_type`; `school \| vacancy` → `extension \| license_area \| language \| grade_band \| subject \| certificate` |

### Allowed Attributes (`DoeAttrKey`)

- **`applicant`:** `status`, `clearance`, `years_experience`, `seniority_years`,
  `tenured`, `principal_release`, `resigned_on`, `statement`,
  `max_commute_minutes`, `applicant_statement` (free text), `home_district`,
  `home_borough`, `lat`, `lon` (home location), `seeking` (boolean; `false`
  when the applicant is off the market: hired, withdrawn or resigned),
  `open_market` (boolean; set on Open Market Transfer applicants while the
  window is open, by the mock feed)
- **`school`:** `dbn`, `district`, `borough`, `grade_band`, `school_type`,
  `hard_to_staff`, `shortage_areas`, `school_need` (free text), `enrolment`,
  `need_index` (Economic Need Index, `0..=1`), `lat`, `lon`
- **`vacancy`:** `license_area`, `setting`, `subject`, `grade_span`,
  `bilingual_language`, `seats`, `posting_start`, `posting_end`,
  `open_market_start`, `open_market_end`, `description`, `vacancy_description`
  (free text)
- **`certificate`:** `code`, `grade_span`, `area`
- **`extension`:** `code`, `kind`, `grade_span`
- **`license_area`:** `shortage_area`
- **`district`:** `number`, `borough`
- **`borough`:** `code`
- **`language`:** `iso_code`

---

## Reading the Market Back (`market/`)

`Market::from_snapshot(&GraphSnapshot)` turns a graph written in this
vocabulary into typed `Applicant`s, `SchoolProfile`s and `Vacancy`s (with the
extra graph facts matching needs: home and school coordinates, home borough
and district, `employed_at`, enrolment, need index). `gale match` builds on
it. Each trait is read from its attribute, else from the typed edge that
carries it (`requires_license`, `for_subject`, `located_in`,
`serves_grade_band`, `requires_extension` + `requires_language` for a
bilingual seat, …). Reading is lenient, as the graph need not be validated:

- A trait the hard rules need but the graph lacks takes its conservative
  value: no `clearance` is `not_started`, no `status` is `new_hire`, a
  certificate without `issued_on` is never valid, no `seats` is 1.
- A node that cannot be read (a vacancy with no grade span, posting window,
  license area or posting school; a school with no grade band) is left out
  and reported as a `MarketIssue`, as is any value that does not parse.
- An applicant with `seeking: false` is not looking for a position and is
  left out of the market (not an issue). No `seeking` means looking.
- `prefers` edges become typed preferences: an applicant's to a borough,
  district, grade band or school type (`ApplicantPreference`), plus
  `max_commute_minutes`; a vacancy's or its school's to an extension,
  license area, language or grade band (`SchoolPreference`). Other targets
  (a single school, a subject) have no typed preference and are skipped.

`ApplicantPreference::is_met_by(vacancy, school, commute)` and
`SchoolPreference::is_met_by(applicant, as_of)` say whether a preference is
met; `gale match` checks commutes at an assumed 3 minutes per straight-line
kilometre.

---

## Mock Worlds (`gale seed world`)

`gale-seed` writes worlds in this vocabulary. External ids are `app:00042`,
`sch:<dbn>`, `vac:<dbn>:<nnn>`, and for shared nodes `cert:<code>`,
`ext:7093`, `lic:<license_area>`, `dist:<nn>`, `boro:<M|X|K|Q|R>`,
`lang:<es|zh>`, `band:<grade band>` and `subj:<subject>`. Modeling choices:

- **Pathways:** `new_hire` → `status: new_hire`; `current_doe` →
  `current_doe` with `principal_release: true` (an administrative transfer);
  `omt_seeking` → `current_doe` with `principal_release: false` (Open Market
  window); `excessed_atr` → `excessed_atr` with its `former_school`. Current
  and OMT teachers are `employed_at` a school of their level.
- **Licenses:** every applicant `holds_license` the license area each
  certificate leads to (`{"appointed": true}` unless a new hire).
- **ICT seats:** an ICT class posts two vacancies at the school, the content
  co-teacher (e.g. `math_7_12`, setting `ict`) and the SWD co-teacher
  (`swd_7_12`, setting `ict`), so a content or an SWD certificate each get
  an ICT seat.
- **Bilingual seats** require `ext:7093` and the language; only applicants
  who speak a language hold the extension.
- **Grade spans:** elementary vacancies are grades `1-5` (Childhood 1–6
  does not cover K), middle `6-8`, high `9-12`.
- **Hard to staff:** a school with an Economic Need Index of at least 0.85.
- **Free text:** `applicant_statement`, `school_need` and
  `vacancy_description` come from sentence templates, not a language model.

## Planted Scenarios (`gale seed scenario`)

Tiny hand-built markets whose right answer is known in advance, so the
eligibility rules, the preference builder and the engine can be checked
end to end. Each lives in its own file in `crates/gale-seed/src/scenarios/`;
`gale seed scenario <name> --out DIR` writes it and `gale seed scenario
--list` lists them. `gale-match`'s `tests/scenarios.rs` loads each into a
fresh store, matches it from both sides under the DOE default policy, checks
`expect.json` and the planted lists, and runs the engine's stability check.

| Name | Setup | Right answer |
|---|---|---|
| `sole-eligible-ranks-last` | Only Alice holds the math certificate; P.S. 11 would rank Bob (20 years) above her | Alice is matched |
| `nobody-licensed` | Nobody holds a math certificate | The vacancy stays open, `no_eligible` |
| `expired-initial-excluded` | Alice's Initial certificate expired before the hiring date; Bob is otherwise equal | Bob is matched; Alice fails with `certificate_expired` |
| `excessed-priority` | An excessed teacher and a higher-scoring new hire, one seat | The excessed teacher (`excessed_priority = "first"`) |
| `omt-window-closed` | A transfer without a principal release on August 20, and a new hire | The transfer fails with `outside_transfer_window`; the new hire is matched |
| `capacity-two` | Two seats, three applicants with 10, 5 and 0 years | The 0-year applicant is unmatched; stable |
| `seniority-tiebreak` | Two teachers scored exactly the same, 3 and 12 years of seniority | The senior one (`tiebreak = "seniority"`; the lottery alone picks the other) |

Each directory holds:

- `ingest.jsonl`: 5 to 22 rows in the vocabulary above (`capacity-two` and
  `seniority-tiebreak` need a row or two over 20).
- `expect.json`: `as_of` (ingest with `--at` and match with `--as-of` at
  it; its date is the hiring date), `matched` (applicant → vacancy),
  `unmatched`, `ineligible` (applicant, vacancy and a `Reason` kind the
  pair must fail with), `open` (vacancy, open seats and why:
  `no_eligible` when nobody passed the hard rules, `unclaimed` when too few
  of those who did ended up there) and `stable`.
- `truth.json`: the preferences planted, as ranked lists rather than
  utility coefficients, because priority and tie-breaks are not linear:
  `{"version":1,"scenario":…,"teacher_prefs":{applicant:[vacancy,…]},
  "school_prefs":{vacancy:[applicant,…]},"outside_option":0}`, best first,
  over the pairs that pass the hard rules. They are the engine's input, so
  the matching can be recomputed from them alone.

---

## Sources

1. **NYSED Office of Teaching Initiatives — Certificate Titles, Codes, and Types:**
   - *Certificate Titles and Codes*: <https://www.nysed.gov/teaching-initiatives/certificate-titles-and-codes>
   - *Classroom Teacher Chart of Titles*: <https://www.nysed.gov/teaching-initiatives/classroom-chart-titles>
   - *Types of Certificates and Licenses* (Initial 5 yr, Professional indefinite with 5-yr registration / 100 CTLE hours, Transitional A/B/C up to 3 yr, Internship up to 2 yr, Supplementary): <https://www.highered.nysed.gov/tcert/certificate/typesofcerts.html> (redirected via <https://www.nysed.gov/teaching-initiatives>)
   - *Students with Disabilities (All Grades) & Grades 7–12 Special Class Subject Area Extensions (effective July 1, 2021)*: NYSED Office of Teaching Initiatives guidance on SWD All Grades (`0254`), SWD 7–12 Generalist (`0086`), ICT vs. self-contained content extensions (`0103`–`0109`), and Bilingual Education Extension (`7093`).
2. **NYC Department of Education (NYCPS) Hiring & Clearance:**
   - *TeachNYC* (hiring pathways, certification, shortage areas, Extended Certification Program): <https://www.teachnyc.net>
   - *NYCPS Office of Personnel Investigation (OPI) / PETS / Applicant Gateway / IdentoGO Fingerprinting & HR Connect*: <https://www.schools.nyc.gov/careers/working-at-the-doe>
   - *District 75 (Citywide Special Education)*: <https://www.schools.nyc.gov/learning/special-education/school-settings/district-75>
   - Vendored NYC school skeleton (`data/nyc/schools.csv`, 2019–2021 NYC Open Data vintage): see [`data/SOURCES.md`](../data/SOURCES.md).
   - Vendored NYSED staffing and teacher turnover (`data/nysed/staff_nyc.csv`, `data/nysed/turnover_trend.csv`) and the DBN → BEDS crosswalk (`data/nysed/dbn_crosswalk.csv`): see [`data/SOURCES.md`](../data/SOURCES.md). School-level aggregates only, never evidence about individual teachers. NYSED reports no school-level turnover for DOE (non-charter) schools, and its turnover leaves out moves between DOE schools, so it is a lower bound on "left this school".
3. **United Federation of Teachers (UFT) / NYC DOE Collective Bargaining Agreement:**
   - *Article 18 (Transfers and Staffing / Open Market Transfer Plan)* — mid-April to early August annual Open Market Transfer window; post-deadline administrative transfers require a principal release; hardship transfer provisions: <https://www.uft.org/your-rights/contracts/doe-contract>
   - *Article 17B (Excessing / Absent Teacher Reserve & Citywide Seniority)* — citywide seniority within license/tenure area, post-2021–22 district vacancy placement for excessed teachers, and Withdrawal of Resignation 5-year tenure reinstatement window: <https://www.uft.org/your-rights/know-your-rights/excessing> and <https://www.uft.org/your-rights/know-your-rights/resigning-and-returning>.

---

## Assumptions & Simplifications

Everything below is a deliberate modeling assumption and may need refinement as
real DOE feeds are integrated:

1. **Default Open Market Transfer window (`April 15 – August 7`):** Exact
   opening and closing dates shift by a few days each school year (for example,
   August 7 in recent cycles). `Vacancy::open_market_window` allows per-year
   overrides; when unset, `DateWindow::standard_open_market(year)` assumes April
   15 through August 7 inclusive.
2. **Valid NYSED certificate is always required:** Even when an applicant holds
   an active `DoeLicense` appointment, `eligible` requires at least one valid
   NYSED certificate satisfying `data/doe/license_rules.csv` on `as_of` (per NY
   Education Law § 3001). Legacy pre-2004 NYC-only licenses without an NYSED
   certificate code are not modeled separately.
3. **Certificate expiration representation:** `Certificate::expires_on` is `None`
   for indefinite credentials (`Professional`, `Permanent`) and `Some(date)` for
   time-limited credentials (`Initial`, `Transitional`, `Internship`,
   `Supplementary`). Program withdrawal (for `Transitional`/`Internship`) or
   lapsed 5-year CTLE registration (for `Professional`) is represented by
   setting `active = false`.
4. **Hardship transfers and Rule 10 protections:** Hardship transfers (UFT
   Article 18B) are modeled identically to `CurrentDoe { principal_release: true }`
   for window-gating purposes. "Rule 10" 20-year return rights and Jarema credit
   for probationary reduction are not yet modeled as separate hard gates.
5. **CTE and world-language license coverage:** `data/doe/license_rules.csv`
   covers the 40 most common NYC DOE classroom license areas (early childhood,
   childhood, ELA, math, social studies, sciences, SWD B–2 / 1–6 / 5–9 / 7–12 /
   All, ESOL, literacy, arts, PE/health, major world languages, CS, library,
   speech/deaf/blind, and core all-grade CTE areas). Individual 7–12 trade-code
   CTE titles (`8xxx` in `data/nysed/titles.csv`) can be appended as rows in
   `data/doe/license_rules.csv` without changing Rust code.
6. **Self-contained SWD grades 5–9 and 7–12 non-core subjects:** In
   `data/doe/license_rules.csv`, self-contained special classes in core academic
   subjects (`math`, `ela`, `social_studies`, `biology`, `chemistry`,
   `earth_science`, `physics`) require a matching subject extension or content
   certificate; non-core / adaptive `Subject::SpecialEducation` self-contained
   classes (e.g. District 75) accept the base SWD certificate (`0086`/`0254`).
   Statements of Continued Eligibility (SOCE, application deadline June 30,
   2021) are not modeled as a separate credential type.
7. **Geographic willingness is soft / separate from hard legal eligibility:**
   `Applicant::willing_boroughs` and `willing_districts` are exposed on
   `Applicant` as preference/filtering inputs for preference-list generation,
   while `eligible()` enforces legal and contractual gates only.
