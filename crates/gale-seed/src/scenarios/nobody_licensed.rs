//! `nobody-licensed`: a vacancy nobody may fill stays open.
//!
//! P.S. 11 posts one middle-school math seat. Alice and Bob are cleared and
//! certified, but only in ESOL, so neither passes the license rule: the
//! seat stays open, with reason `no_eligible`.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "nobody-licensed",
    setup: "No applicant holds a certificate for P.S. 11's math seat",
    answer: "The vacancy stays open, with reason `no_eligible`",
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
{"type":"node","kind":"certificate","external_id":"cert:7080","label":"English to Speakers of Other Languages"}
{"type":"node","kind":"applicant","external_id":"app:alice","label":"Alice"}
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:7080","value":{"cert_type":"professional","issued_on":"2020-09-01"}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:7080","value":{"cert_type":"professional","issued_on":"2018-09-01"}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "nobody-licensed",
  "as_of": "2026-06-15T09:00:00Z",
  "matched": {},
  "unmatched": ["app:alice", "app:bob"],
  "ineligible": [
    {"applicant": "app:alice", "vacancy": "vac:15K011:001", "reason": "missing_matching_certificate"},
    {"applicant": "app:bob", "vacancy": "vac:15K011:001", "reason": "missing_matching_certificate"}
  ],
  "open": [{"vacancy": "vac:15K011:001", "open_seats": 1, "reason": "no_eligible"}],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "nobody-licensed",
  "teacher_prefs": {"app:alice": [], "app:bob": []},
  "school_prefs": {"vac:15K011:001": []},
  "outside_option": 0
}"#,
};
