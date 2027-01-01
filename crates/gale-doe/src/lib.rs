//! `gale-doe` — the domain: NYC DOE teacher hiring.
//!
//! Models NYSED certificates and extensions, NYC DOE license areas, schools,
//! vacancies, typed preference traits, data-driven hard eligibility rules
//! (`data/doe/license_rules.csv`), the DOE graph schema validator for
//! `gale-store`, what gaps in hiring history rule out, and stored history as
//! `gale-sim` observation rows (`observe`).

pub mod applicant;
pub mod credentials;
pub mod data;
pub mod eligibility;
pub mod employer;
pub mod grade;
pub mod history;
pub mod ids;
pub mod market;
pub mod observe;
pub mod preferences;
pub mod schema;

pub use applicant::{
    Applicant, ApplicantStatus, ClearanceStatus, FreeTextStatement, Language, Seniority,
    StatementKind,
};
pub use credentials::{
    Certificate, CertificateType, DoeLicense, Extension, ExtensionKind, LicenseArea, Subject,
    TenureArea, BILINGUAL_EXTENSION_CODE, GIFTED_EXTENSION_CODE,
};
pub use eligibility::{eligible, eligible_with_rules, Reason};
pub use employer::{
    DateWindow, DateWindowError, InstructionalSetting, SchoolProfile, SchoolType, Vacancy,
};
pub use grade::{Grade, GradeParseError, GradeSpan};
pub use history::HistoryGap;
pub use ids::{ApplicantId, CertificateCode, DistrictNumber, IdError, SchoolDbn, VacancyId};
pub use market::{
    GeoPoint, Market, MarketApplicant, MarketIssue, MarketSchool, MarketVacancy, NodeRef,
};
pub use preferences::{ApplicantPreference, PreferenceError, SchoolPreference, WeightedTrait};
pub use schema::{DoeAttrKey, DoeNodeKind, DoeRelation, DoeSchema};
