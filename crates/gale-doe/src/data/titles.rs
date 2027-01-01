//! Vendored NYSED classroom certificate titles (`data/nysed/titles.csv`).

use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::DataError;

const TITLES_CSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/nysed/titles.csv"
));

/// Coarse subject / certification area for an NYSED classroom title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertificateArea {
    Childhood,
    Ela,
    Math,
    Science,
    SocialStudies,
    Swd,
    Tesol,
    BilingualExt,
    Arts,
    Pe,
    Cte,
    Other,
}

impl CertificateArea {
    /// All twelve certificate areas.
    pub const ALL: [Self; 12] = [
        Self::Childhood,
        Self::Ela,
        Self::Math,
        Self::Science,
        Self::SocialStudies,
        Self::Swd,
        Self::Tesol,
        Self::BilingualExt,
        Self::Arts,
        Self::Pe,
        Self::Cte,
        Self::Other,
    ];
}

impl fmt::Display for CertificateArea {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Childhood => "childhood",
            Self::Ela => "ela",
            Self::Math => "math",
            Self::Science => "science",
            Self::SocialStudies => "social_studies",
            Self::Swd => "swd",
            Self::Tesol => "tesol",
            Self::BilingualExt => "bilingual_ext",
            Self::Arts => "arts",
            Self::Pe => "pe",
            Self::Cte => "cte",
            Self::Other => "other",
        };
        f.write_str(label)
    }
}

impl FromStr for CertificateArea {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "childhood" => Ok(Self::Childhood),
            "ela" => Ok(Self::Ela),
            "math" => Ok(Self::Math),
            "science" => Ok(Self::Science),
            "social_studies" => Ok(Self::SocialStudies),
            "swd" => Ok(Self::Swd),
            "tesol" => Ok(Self::Tesol),
            "bilingual_ext" => Ok(Self::BilingualExt),
            "arts" => Ok(Self::Arts),
            "pe" => Ok(Self::Pe),
            "cte" => Ok(Self::Cte),
            "other" => Ok(Self::Other),
            other => Err(other.to_string()),
        }
    }
}

/// A single NYSED classroom certificate title from `data/nysed/titles.csv`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificateTitle {
    pub code: String,
    pub title: String,
    pub grade_span: String,
    pub area: CertificateArea,
}

#[derive(Deserialize)]
struct TitleRow {
    code: String,
    title: String,
    grade_span: String,
    area: String,
}

/// Return all vendored NYSED classroom certificate titles, parsed once from
/// the embedded CSV.
pub fn titles() -> &'static [CertificateTitle] {
    static CACHE: OnceLock<Vec<CertificateTitle>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_titles(TITLES_CSV).expect("vendored data/nysed/titles.csv must be valid")
    })
}

fn parse_titles(input: &str) -> Result<Vec<CertificateTitle>, DataError> {
    let mut reader = csv::Reader::from_reader(input.as_bytes());
    let mut out = Vec::new();

    for (idx, record) in reader.deserialize::<TitleRow>().enumerate() {
        let row_num = idx + 2; // 1-indexed, accounting for header line
        let raw = record?;

        let code = raw.code.trim().to_string();
        if code.is_empty() {
            return Err(DataError::MissingField {
                row: row_num,
                field: "code",
            });
        }

        let title = raw.title.trim().to_string();
        if title.is_empty() {
            return Err(DataError::MissingField {
                row: row_num,
                field: "title",
            });
        }

        let grade_span = raw.grade_span.trim().to_string();
        if grade_span.is_empty() {
            return Err(DataError::MissingField {
                row: row_num,
                field: "grade_span",
            });
        }

        let area = raw
            .area
            .trim()
            .parse::<CertificateArea>()
            .map_err(|value| DataError::InvalidArea {
                row: row_num,
                value,
            })?;

        out.push(CertificateTitle {
            code,
            title,
            grade_span,
            area,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn vendored_titles_include_swd_tesol_math_and_bilingual_ext() {
        // Load the embedded NYSED classroom certificate catalog.
        let list = titles();

        // Sensible floor: NYSED has well over 100 active classroom titles + CTE.
        assert!(
            list.len() >= 100,
            "expected at least 100 certificate titles, got {}",
            list.len()
        );

        let mut seen_codes = HashSet::with_capacity(list.len());
        let mut seen_areas = HashSet::new();

        for cert in list {
            assert!(!cert.code.is_empty());
            assert!(
                seen_codes.insert(cert.code.as_str()),
                "duplicate NYSED code: {}",
                cert.code
            );
            assert!(!cert.title.is_empty(), "blank title for {}", cert.code);
            assert!(
                !cert.grade_span.is_empty(),
                "blank grade_span for {}",
                cert.code
            );
            seen_areas.insert(cert.area);
        }

        // Core high-need areas required by NYC DOE hiring must be present.
        for required in [
            CertificateArea::Swd,
            CertificateArea::Tesol,
            CertificateArea::Math,
            CertificateArea::BilingualExt,
        ] {
            assert!(
                seen_areas.contains(&required),
                "required area {required} missing from titles.csv"
            );
        }

        // Every defined area should have at least one certificate title.
        for area in CertificateArea::ALL {
            assert!(
                seen_areas.contains(&area),
                "area {area} missing from titles.csv"
            );
        }

        // Spot-check canonical NYSED certificate codes.
        let by_code = |code: &str| list.iter().find(|t| t.code == code);
        assert_eq!(by_code("5130").map(|t| t.area), Some(CertificateArea::Math));
        assert_eq!(
            by_code("7080").map(|t| t.area),
            Some(CertificateArea::Tesol)
        );
        assert_eq!(
            by_code("7093").map(|t| t.area),
            Some(CertificateArea::BilingualExt)
        );
        assert_eq!(by_code("0254").map(|t| t.area), Some(CertificateArea::Swd));
    }

    #[test]
    fn malformed_certificate_rows_are_rejected() {
        let bad_area = "code,title,grade_span,area\n1021,Superintendent,all,admin\n";
        assert!(matches!(
            parse_titles(bad_area),
            Err(DataError::InvalidArea { row: 2, .. })
        ));

        let blank_code = "code,title,grade_span,area\n,Mathematics 7-12,7-12,math\n";
        assert!(matches!(
            parse_titles(blank_code),
            Err(DataError::MissingField {
                row: 2,
                field: "code"
            })
        ));
    }
}
