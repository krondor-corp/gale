//! Error types for parsing vendored DOE and NYSED CSV datasets.

use thiserror::Error;

/// Errors returned while parsing the vendored school or certificate CSVs.
#[derive(Debug, Error)]
pub enum DataError {
    #[error("csv parse error: {0}")]
    Csv(#[from] csv::Error),

    #[error("missing required field `{field}` in row {row}")]
    MissingField { row: usize, field: &'static str },

    #[error("invalid district `{value}` in row {row}")]
    InvalidDistrict { row: usize, value: u8 },

    #[error("unknown borough code `{value}` in row {row}")]
    InvalidBorough { row: usize, value: String },

    #[error("unknown school band `{value}` in row {row}")]
    InvalidBand { row: usize, value: String },

    #[error("invalid coordinates ({lat}, {lon}) in row {row}")]
    InvalidCoordinates { row: usize, lat: f64, lon: f64 },

    #[error("economic need index `{value}` is outside 0..=1 in row {row}")]
    InvalidNeedIndex { row: usize, value: f64 },

    #[error("unknown certificate area `{value}` in row {row}")]
    InvalidArea { row: usize, value: String },

    #[error("unknown license area `{value}` in row {row}")]
    InvalidLicenseArea { row: usize, value: String },

    #[error("unknown instructional setting `{value}` in row {row}")]
    InvalidSetting { row: usize, value: String },

    #[error("unknown subject `{value}` in row {row}")]
    InvalidSubject { row: usize, value: String },

    #[error("invalid NYSED certificate code `{value}` in row {row}")]
    InvalidCertificateCode { row: usize, value: String },

    #[error("invalid grade span `{value}` in row {row}")]
    InvalidGradeSpan { row: usize, value: String },
}
