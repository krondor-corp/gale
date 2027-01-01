//! A small Brooklyn market shared by the unit tests.
//!
//! P.S. 11 (Brooklyn, hard to staff) posts one middle-school math seat and a
//! two-seat ESOL class; P.S. 42 (Queens) posts one math seat. Applying:
//!
//! - **Alice**: current DOE teacher with a release, 20 years, math, bilingual
//!   in Spanish, lives in Brooklyn, prefers the k8 band;
//! - **Bob**: excessed math teacher, no years recorded, lives in Queens;
//! - **Carol**: math certificate but fingerprints pending — eligible for
//!   nothing;
//! - **Dan**: new hire, ESOL.

use std::io::Cursor;

use chrono::{DateTime, TimeZone, Utc};
use gale_semantic::SemanticStore;
use gale_store::{ingest_reader, IngestOptions};

pub const FEED: &str = r#"
{"type":"node","kind":"school","external_id":"sch:15K011","label":"P.S. 11"}
{"type":"node","kind":"school","external_id":"sch:24Q042","label":"P.S. 42"}
{"type":"node","kind":"grade_band","external_id":"band:k8","label":"k8"}
{"type":"node","kind":"license_area","external_id":"lic:math_5_9","label":"math_5_9"}
{"type":"node","kind":"license_area","external_id":"lic:esol","label":"esol"}
{"type":"node","kind":"certificate","external_id":"cert:4013","label":"Mathematics (grades 5-9)"}
{"type":"node","kind":"certificate","external_id":"cert:7080","label":"English to Speakers of Other Languages"}
{"type":"node","kind":"extension","external_id":"ext:7093","label":"Bilingual Education Extension"}
{"type":"attr","node":"cert:4013","key":"code","value":"4013"}
{"type":"attr","node":"cert:7080","key":"code","value":"7080"}
{"type":"attr","node":"ext:7093","key":"code","value":"7093"}
{"type":"attr","node":"ext:7093","key":"kind","value":"bilingual"}
{"type":"attr","node":"sch:15K011","key":"grade_band","value":"k8"}
{"type":"attr","node":"sch:15K011","key":"hard_to_staff","value":true}
{"type":"attr","node":"sch:15K011","key":"lat","value":40.67}
{"type":"attr","node":"sch:15K011","key":"lon","value":-73.98}
{"type":"attr","node":"sch:24Q042","key":"grade_band","value":"k8"}
{"type":"attr","node":"sch:24Q042","key":"lat","value":40.74}
{"type":"attr","node":"sch:24Q042","key":"lon","value":-73.87}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:001","label":"math at P.S. 11"}
{"type":"node","kind":"vacancy","external_id":"vac:15K011:002","label":"ESOL at P.S. 11"}
{"type":"node","kind":"vacancy","external_id":"vac:24Q042:001","label":"math at P.S. 42"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:001"}
{"type":"edge","src":"sch:15K011","rel":"has_vacancy","dst":"vac:15K011:002"}
{"type":"edge","src":"sch:24Q042","rel":"has_vacancy","dst":"vac:24Q042:001"}
{"type":"edge","src":"vac:15K011:001","rel":"requires_license","dst":"lic:math_5_9"}
{"type":"edge","src":"vac:15K011:002","rel":"requires_license","dst":"lic:esol"}
{"type":"edge","src":"vac:24Q042:001","rel":"requires_license","dst":"lic:math_5_9"}
{"type":"attr","node":"vac:15K011:001","key":"subject","value":"math"}
{"type":"attr","node":"vac:15K011:001","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:001","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:001","key":"posting_end","value":"2026-07-31"}
{"type":"attr","node":"vac:15K011:002","key":"subject","value":"esol"}
{"type":"attr","node":"vac:15K011:002","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:15K011:002","key":"seats","value":2}
{"type":"attr","node":"vac:15K011:002","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:15K011:002","key":"posting_end","value":"2026-07-31"}
{"type":"attr","node":"vac:24Q042:001","key":"subject","value":"math"}
{"type":"attr","node":"vac:24Q042:001","key":"grade_span","value":"6-8"}
{"type":"attr","node":"vac:24Q042:001","key":"posting_start","value":"2026-05-01"}
{"type":"attr","node":"vac:24Q042:001","key":"posting_end","value":"2026-07-31"}
{"type":"node","kind":"applicant","external_id":"app:alice","label":"Alice"}
{"type":"node","kind":"applicant","external_id":"app:bob","label":"Bob"}
{"type":"node","kind":"applicant","external_id":"app:carol","label":"Carol"}
{"type":"node","kind":"applicant","external_id":"app:dan","label":"Dan"}
{"type":"edge","src":"app:alice","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2006-09-01"}}
{"type":"edge","src":"app:alice","rel":"holds_license","dst":"lic:math_5_9","value":{"appointed":true}}
{"type":"edge","src":"app:alice","rel":"holds_extension","dst":"ext:7093","value":{"issued_on":"2010-01-01","language":"spanish"}}
{"type":"edge","src":"app:alice","rel":"prefers","dst":"band:k8","weight":1.0}
{"type":"attr","node":"app:alice","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:alice","key":"status","value":{"kind":"current_doe","current_school":"15K011","principal_release":true}}
{"type":"attr","node":"app:alice","key":"years_experience","value":20}
{"type":"attr","node":"app:alice","key":"home_borough","value":"K"}
{"type":"attr","node":"app:alice","key":"lat","value":40.68}
{"type":"attr","node":"app:alice","key":"lon","value":-73.97}
{"type":"edge","src":"app:bob","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"professional","issued_on":"2012-09-01"}}
{"type":"edge","src":"app:bob","rel":"holds_license","dst":"lic:math_5_9","value":{"appointed":true}}
{"type":"attr","node":"app:bob","key":"clearance","value":"cleared"}
{"type":"attr","node":"app:bob","key":"status","value":{"kind":"excessed_atr"}}
{"type":"attr","node":"app:bob","key":"home_borough","value":"Q"}
{"type":"attr","node":"app:bob","key":"lat","value":40.75}
{"type":"attr","node":"app:bob","key":"lon","value":-73.88}
{"type":"edge","src":"app:carol","rel":"holds_certificate","dst":"cert:4013","value":{"cert_type":"initial","issued_on":"2024-09-01","expires_on":"2029-09-01"}}
{"type":"attr","node":"app:carol","key":"clearance","value":"pending"}
{"type":"edge","src":"app:dan","rel":"holds_certificate","dst":"cert:7080","value":{"cert_type":"initial","issued_on":"2025-09-01","expires_on":"2030-09-01"}}
{"type":"edge","src":"app:dan","rel":"holds_license","dst":"lic:esol","value":{"appointed":false}}
{"type":"attr","node":"app:dan","key":"clearance","value":"cleared"}
"#;

/// June 1, 2026, 09:00 UTC: the day the feed is ingested.
pub fn june(day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 6, day, 9, 0, 0).unwrap()
}

/// An in-memory store holding [`FEED`] as revision 1, ingested on June 1.
pub fn store() -> SemanticStore {
    let mut store = SemanticStore::open_in_memory().unwrap();
    ingest(&mut store, june(1), FEED);
    store
}

/// Ingest `jsonl` as one revision at `at`.
pub fn ingest(store: &mut SemanticStore, at: DateTime<Utc>, jsonl: &str) {
    ingest_reader(
        store.db_mut(),
        Cursor::new(jsonl),
        &IngestOptions::new("test", at),
    )
    .unwrap();
}
