//! Vendored public reference data for NYC DOE schools and NYSED classroom
//! certificate titles.
//!
//! Both datasets are embedded at compile time with `include_str!` from `data/`
//! so tests and callers never touch the network. Run `make refresh-data` to
//! rebuild the CSVs from NYC Open Data and NYSED.

mod error;
mod rules;
mod schools;
mod titles;

pub use error::DataError;
pub use rules::{license_rules, LicenseRule};
pub use schools::{schools, Borough, School, SchoolBand};
pub use titles::{titles, CertificateArea, CertificateTitle};
