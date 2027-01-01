//! `omt-window-closed`: transfers wait for the Open Market window (UFT
//! Article 18).
//!
//! P.S. 11 posts a middle-school math seat open through September. On
//! August 20, after the standard Open Market window (April 15 – August 7)
//! has closed, Alice, a current DOE teacher at P.S. 1 with 10 years and no
//! principal release, cannot transfer, however well she scores; Bob, a new
//! hire, is not bound by the window and gets the seat.

use super::Scenario;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "omt-window-closed",
    setup: "A transfer applicant applies after the Open Market window has closed",
    answer: "The transfer applicant is not matchable; the new hire gets the seat",
    rows: r#"
{"type":"node","kind":"school","external_id":"sch:15K011","label":"P.S. 11"}
{"type":"attr","node":"sch:15K011","key":"grade_band","value":"k8"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:001","label":"math at P.S. 11"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:001"}
{"type":"attr","node":"vac:15K011:001","key":"license_area","value":"math_5_9"}
{"type":"attr","node":"vac:15K011:001","key":"subject","value":"math"}
{"type":"attr","node":"vac:15K011:001","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:001","key":"posting_start","value":"2026-08-01"}
{"type":"attr","node":"vac:15K011:001","key":"posting_end","value":"2026-09-30"}
{"type":"node","kind":"certificate","external_id":"cert:4013","label":"Mathematics (grades 5-9)"}
{"type":"node","kind":"applicant","external_id":"app:alice","label":"Alice"}
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2016-09-01"}}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:alice","key":"status","value":{"kind":"current_doe","current_school":"13K001","principal_release":false}}
{"type":"attr","node":"app:alice","key":"years_experience","value":10}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"initial","issued_on":"2026-06-01","expires_on":"2031-06-01"}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
"#,
    expect: r#"{
  "version": 1,
  "scenario": "omt-window-closed",
  "as_of": "2026-08-20T09:00:00Z",
  "matched": {"app:bob": "vac:15K011:001"},
  "unmatched": ["app:alice"],
  "ineligible": [
    {"applicant": "app:alice", "vacancy": "vac:15K011:001", "reason": "outside_transfer_window"}
  ],
  "stable": true
}"#,
    truth: r#"{
  "version": 1,
  "scenario": "omt-window-closed",
  "teacher_prefs": {"app:alice": [], "app:bob": ["vac:15K011:001"]},
  "school_prefs": {"vac:15K011:001": ["app:bob"]},
  "outside_option": 0
}"#,
};
