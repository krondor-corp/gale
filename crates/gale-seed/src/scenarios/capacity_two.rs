//! `capacity-two`: a two-seat vacancy takes its top two.
//!
//! P.S. 11 posts two middle-school math seats. Alice (10 years), Bob (5)
//! and Carol (none) are all eligible, and P.S. 11 ranks them by experience:
//! Alice and Bob get the seats, Carol is unmatched, and nobody blocks.
//!
//! 22 rows, two over the usual 20: three applicants need a node, a
//! certificate and a clearance each, and two of them an experience.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "capacity-two",
    setup: "Two seats, three eligible applicants with 10, 5 and 0 years",
    answer: "The lowest-ranked applicant (Carol) is unmatched, and the result is stable",
    rows: r#"
{"type":"node","kind":"school","external_id":"sch:15K011","label":"P.S. 11"}
{"type":"attr","node":"sch:15K011","key":"grade_band","value":"k8"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:001","label":"math at P.S. 11"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:001"}
{"type":"attr","node":"vac:15K011:001","key":"license_area","value":"math_5_9"}
{"type":"attr","node":"vac:15K011:001","key":"subject","value":"math"}
{"type":"attr","node":"vac:15K011:001","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:001","key":"seats","value":2}
{"type":"attr","node":"vac:15K011:001","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:001","key":"posting_end","value":"2026-07-31"}
{"type":"node","kind":"certificate","external_id":"cert:4013","label":"Mathematics (grades 5-9)"}
{"type":"node","kind":"applicant","external_id":"app:alice","label":"Alice"}
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2016-09-01"}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:alice","key":"years_experience","value":10}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2021-09-01"}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:bob","key":"years_experience","value":5}
{"type":"node","kind":"applicant","external_id":"app:carol","label":"Carol"}
{"type":"edge","src":"app:carol","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"initial","issued_on":"2026-06-01","expires_on":"2031-06-01"}}
{"type":"attr","node":"app:carol","key":"clearance","value":"cleared"}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "capacity-two",
  "as_of": "2026-06-15T09:00:00Z",
  "matched": {"app:alice": "vac:15K011:001", "app:bob": "vac:15K011:001"},
  "unmatched": ["app:carol"],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "capacity-two",
  "teacher_prefs": {
    "app:alice": ["vac:15K011:001"],
    "app:bob": ["vac:15K011:001"],
    "app:carol": ["vac:15K011:001"]
  },
  "school_prefs": {"vac:15K011:001": ["app:alice", "app:bob", "app:carol"]},
  "outside_option": 0
}"#,
};
