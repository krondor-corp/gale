//! `sole-eligible-ranks-last`: eligibility comes before preference.
//!
//! P.S. 11 posts one middle-school math seat. Alice holds the Mathematics
//! 5–9 certificate and no experience; Bob has 20 years but no math
//! certificate. On experience P.S. 11 would rank Bob first and Alice last,
//! but Bob fails the hard rules, so Alice is the only one on its list and
//! gets the seat.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "sole-eligible-ranks-last",
    setup: "Only Alice is licensed for P.S. 11's math seat, and P.S. 11 would rank her last",
    answer: "Alice is matched to P.S. 11",
    rows: r#"
{"type":"node","kind":"school","external_id":"sch:15K011","label":"P.S. 11"}
{"type":"attr","node":"sch:15K011","key":"grade_band","value":"k8"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:001","label":"math at P.S. 11"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:001"}
{"type":"attr","node":"vac:15K011:001","key":"license_area","value":"math_5_9"}
{"type":"attr","node":"vac:15K011:001","key":"subject","value":"math"}
{"type":"attr","node":"vac:15K011:001","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:001","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:001","key":"posting_end","value":"2026-07-31"}
{"type":"node","kind":"certificate","external_id":"cert:4013","label":"Mathematics (grades 5-9)"}
{"type":"node","kind":"applicant","external_id":"app:alice","label":"Alice"}
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2020-09-01"}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:bob","key":"years_experience","value":20}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "sole-eligible-ranks-last",
  "as_of": "2026-06-15T09:00:00Z",
  "matched": {"app:alice": "vac:15K011:001"},
  "unmatched": ["app:bob"],
  "ineligible": [
    {"applicant": "app:bob", "vacancy": "vac:15K011:001", "reason": "missing_matching_certificate"}
  ],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "sole-eligible-ranks-last",
  "teacher_prefs": {"app:alice": ["vac:15K011:001"], "app:bob": []},
  "school_prefs": {"vac:15K011:001": ["app:alice"]},
  "outside_option": 0
}"#,
};
