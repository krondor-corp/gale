//! `excessed-priority`: excessed teachers are placed first (UFT Article 17B).
//!
//! P.S. 11 posts one middle-school math seat. Alice is an excessed (ATR)
//! math teacher with no recorded experience; Bob is a new hire with 30
//! years elsewhere, whom P.S. 11 would score higher (30 × 0.08 against the
//! excessed weight of 1.0). Under the DOE default (`excessed_priority =
//! "first"`) every eligible excessed teacher is ranked above everyone else,
//! so Alice gets the seat.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "excessed-priority",
    setup: "An excessed teacher and a higher-scoring new hire compete for one seat",
    answer: "The excessed teacher gets it, under the DOE default policy",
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
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2012-09-01"}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:alice","key":"status","value":{"kind":"excessed_atr"}}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"1996-09-01"}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:bob","key":"years_experience","value":30}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "excessed-priority",
  "as_of": "2026-06-15T09:00:00Z",
  "matched": {"app:alice": "vac:15K011:001"},
  "unmatched": ["app:bob"],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "excessed-priority",
  "teacher_prefs": {"app:alice": ["vac:15K011:001"], "app:bob": ["vac:15K011:001"]},
  "school_prefs": {"vac:15K011:001": ["app:alice", "app:bob"]},
  "outside_option": 0
}"#,
};
