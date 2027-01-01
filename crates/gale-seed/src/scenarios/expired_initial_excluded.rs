//! `expired-initial-excluded`: an expired certificate does not count.
//!
//! P.S. 11 posts one middle-school math seat. Alice and Bob hold the same
//! Initial Mathematics 5–9 certificate, issued the same day, and are
//! otherwise equal; Alice's expired on May 31, before the June 15 hiring
//! date, and Bob's runs to September. Bob is matched; Alice is not eligible.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "expired-initial-excluded",
    setup: "Alice's Initial certificate expired before the hiring date; Bob is otherwise equal",
    answer: "Bob is matched, and Alice is not eligible",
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
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"initial","issued_on":"2021-09-01","expires_on":"2026-05-31"}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"initial","issued_on":"2021-09-01","expires_on":"2026-09-01"}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "expired-initial-excluded",
  "as_of": "2026-06-15T09:00:00Z",
  "matched": {"app:bob": "vac:15K011:001"},
  "unmatched": ["app:alice"],
  "ineligible": [
    {"applicant": "app:alice", "vacancy": "vac:15K011:001", "reason": "certificate_expired"}
  ],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "expired-initial-excluded",
  "teacher_prefs": {"app:alice": [], "app:bob": ["vac:15K011:001"]},
  "school_prefs": {"vac:15K011:001": ["app:bob"]},
  "outside_option": 0
}"#,
};
