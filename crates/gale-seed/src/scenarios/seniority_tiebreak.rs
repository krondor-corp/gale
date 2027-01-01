//! `seniority-tiebreak`: seniority breaks an exact tie (UFT Article 17B).
//!
//! P.S. 11 posts one middle-school math seat. Alice and Bob hold the same
//! certificate and math license and score exactly the same; Bob has 12
//! years of seniority in math and Alice 3. Under the DOE default
//! (`tiebreak = "seniority"`, set in `policy/doe.toml`) the senior teacher
//! is ranked first, so Bob gets the seat. The seeded lottery alone would
//! have picked Alice (at seed 0), so the answer is seniority's, not luck's.
//!
//! 21 rows, one over the usual 20: seniority is counted in a license area,
//! so both teachers need a `holds_license` edge to it.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "seniority-tiebreak",
    setup: "Two teachers the school scores exactly the same, with 3 and 12 years of seniority",
    answer: "Seniority decides: the senior teacher (Bob) gets the seat",
    rows: r#"
{"type":"node","kind":"school","external_id":"sch:15K011","label":"P.S. 11"}
{"type":"attr","node":"sch:15K011","key":"grade_band","value":"k8"}
{"type":"node","kind":"license_area","external_id":"lic:math_5_9","label":"math_5_9"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:001","label":"math at P.S. 11"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:001"}
{"type":"edge","src":"vac:15K011:001","rel":"requires_license","dst":"lic:math_5_9"}
{"type":"attr","node":"vac:15K011:001","key":"subject","value":"math"}
{"type":"attr","node":"vac:15K011:001","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:001","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:001","key":"posting_end","value":"2026-07-31"}
{"type":"node","kind":"certificate","external_id":"cert:4013","label":"Mathematics (grades 5-9)"}
{"type":"node","kind":"applicant","external_id":"app:alice","label":"Alice"}
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2014-09-01"}}
{"type":"edge","src":"app:alice","rel":"holds_license","dst":"lic:math_5_9","value":{"appointed":true}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:alice","key":"seniority_years","value":3}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2014-09-01"}}
{"type":"edge","src":"app:bob","rel":"holds_license","dst":"lic:math_5_9","value":{"appointed":true}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:bob","key":"seniority_years","value":12}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "seniority-tiebreak",
  "as_of": "2026-06-15T09:00:00Z",
  "matched": {"app:bob": "vac:15K011:001"},
  "unmatched": ["app:alice"],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "seniority-tiebreak",
  "teacher_prefs": {"app:alice": ["vac:15K011:001"], "app:bob": ["vac:15K011:001"]},
  "school_prefs": {"vac:15K011:001": ["app:bob", "app:alice"]},
  "outside_option": 0
}"#,
};
