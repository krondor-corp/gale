# Preliminary simulations

First look at what gale's matching does on NYC-shaped data. **Simulated**: synthetic applicants, the real NYC school list from `data/nyc/schools.csv` (2019–21), and the prototype's rough rules, not `gale-doe`'s. Numbers are illustrative, not findings.

The setup: 500 applicants, about 100 schools sampled from the real list, about 0.8 seats per applicant, 200 random trials. Eligibility is a hard filter (clearance, valid certificate, license area, grade band). Applicants prefer their home borough and the right grade band, and mildly avoid hard-to-staff schools. Schools prefer experience, the bilingual extension, and excessed teachers. Many-to-one deferred acceptance, both sides proposing; every matching checked for blocking pairs (none, in every trial).

![Fill rate by license area](fill-by-area.svg)

Bilingual and TESOL seats fill least: few applicants hold those licenses. (SWD 7–12 fills well here only because the prototype's demand weights for it are low; gale-seed's distributions fix that.)

![Placed by status](placed-by-status.svg)

New hires are placed least: they rank low on experience, and expired Initial certificates and missing clearance only hit them. About 18% of all applicants are eligible for nothing.

![Fill rate by borough](fill-by-borough.svg)

![Hard-to-staff incentive](policy-hts-incentive.svg)

A policy what-if: add an incentive to hard-to-staff schools in applicants' scores. At about 1 it cancels the default aversion; past that, hard-to-staff fill goes from 77% to 98%, and other schools drop from 87% to 80%. Total placements barely move: the incentive redistributes teachers more than it adds them.

Applicant-proposing and school-proposing agree for 99% of applicants: with short, correlated lists there is almost no room between the two stable extremes.

## Reproduce

```bash
cargo build --release --manifest-path docs/sim/prototype/Cargo.toml
B=docs/sim/prototype/target/release/gale-sim S=data/nyc/schools.csv
$B --schools $S --seed 7 --verbose                  # one 50-person world, every assignment
$B --schools $S --n 500 --trials 200 --dump > base.jsonl
for h in 0 0.5 1 1.5 2 2.5 3 3.5 4; do $B --schools $S --n 500 --trials 100 --hts-bonus $h --dump | grep '"vac"' | sed "s/^{/{\"bonus\":$h,/"; done > sweep.jsonl
python3 docs/sim/make_charts.py docs/sim            # reads base.jsonl and sweep.jsonl from the current directory
```

The site's simulator (`crates/gale-wasm`, `make site`) ports this generator and runs the real `gale-engine` on it in the browser.

`prototype/` is a throwaway one-file generator with rough rules of its own; it is not part of the workspace and does not use `gale seed`, `gale-doe` or `gale match`.
