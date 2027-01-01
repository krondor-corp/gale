//! Vendored NYC DOE school skeleton (`data/nyc/schools.csv`).

use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::DataError;

const SCHOOLS_CSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/nyc/schools.csv"
));

/// One of the five boroughs of New York City, keyed by NYC DOE DBN letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Borough {
    #[serde(rename = "M")]
    Manhattan,
    #[serde(rename = "X")]
    Bronx,
    #[serde(rename = "K")]
    Brooklyn,
    #[serde(rename = "Q")]
    Queens,
    #[serde(rename = "R")]
    StatenIsland,
}

impl Borough {
    /// All five NYC boroughs.
    pub const ALL: [Self; 5] = [
        Self::Manhattan,
        Self::Bronx,
        Self::Brooklyn,
        Self::Queens,
        Self::StatenIsland,
    ];

    /* Getters */

    /// The borough's name (`Brooklyn`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Manhattan => "Manhattan",
            Self::Bronx => "Bronx",
            Self::Brooklyn => "Brooklyn",
            Self::Queens => "Queens",
            Self::StatenIsland => "Staten Island",
        }
    }
}

impl fmt::Display for Borough {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = match self {
            Self::Manhattan => "M",
            Self::Bronx => "X",
            Self::Brooklyn => "K",
            Self::Queens => "Q",
            Self::StatenIsland => "R",
        };
        f.write_str(code)
    }
}

impl FromStr for Borough {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "M" => Ok(Self::Manhattan),
            "X" => Ok(Self::Bronx),
            "K" => Ok(Self::Brooklyn),
            "Q" => Ok(Self::Queens),
            "R" => Ok(Self::StatenIsland),
            other => Err(other.to_string()),
        }
    }
}

/// Grade band served by an NYC school, derived from nonzero grade enrollments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SchoolBand {
    #[serde(rename = "elementary")]
    Elementary,
    #[serde(rename = "middle")]
    Middle,
    #[serde(rename = "high")]
    High,
    #[serde(rename = "k8")]
    K8,
    #[serde(rename = "6-12")]
    Grades6To12,
    #[serde(rename = "k12")]
    K12,
}

impl SchoolBand {
    /// All six school grade bands.
    pub const ALL: [Self; 6] = [
        Self::Elementary,
        Self::Middle,
        Self::High,
        Self::K8,
        Self::Grades6To12,
        Self::K12,
    ];
}

impl fmt::Display for SchoolBand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Elementary => "elementary",
            Self::Middle => "middle",
            Self::High => "high",
            Self::K8 => "k8",
            Self::Grades6To12 => "6-12",
            Self::K12 => "k12",
        };
        f.write_str(label)
    }
}

impl FromStr for SchoolBand {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "elementary" => Ok(Self::Elementary),
            "middle" => Ok(Self::Middle),
            "high" => Ok(Self::High),
            "k8" => Ok(Self::K8),
            "6-12" => Ok(Self::Grades6To12),
            "k12" => Ok(Self::K12),
            other => Err(other.to_string()),
        }
    }
}

/// A single NYC school row from `data/nyc/schools.csv`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct School {
    pub dbn: String,
    pub name: String,
    pub district: u8,
    pub borough: Borough,
    pub band: SchoolBand,
    /// WGS84 latitude of the school's main building.
    pub lat: f64,
    /// WGS84 longitude of the school's main building.
    pub lon: f64,
    /// Total enrolment in the demographic snapshot year.
    pub enrolment: u32,
    /// Economic Need Index as a fraction in `0..=1`.
    pub need_index: f64,
}

#[derive(Deserialize)]
struct SchoolRow {
    dbn: String,
    name: String,
    district: u8,
    borough: String,
    band: String,
    lat: f64,
    lon: f64,
    enrolment: u32,
    need_index: f64,
}

/// Return all vendored NYC schools, parsed once from the embedded CSV.
pub fn schools() -> &'static [School] {
    static CACHE: OnceLock<Vec<School>> = OnceLock::new();
    CACHE.get_or_init(|| {
        parse_schools(SCHOOLS_CSV).expect("vendored data/nyc/schools.csv must be valid")
    })
}

fn parse_schools(input: &str) -> Result<Vec<School>, DataError> {
    let mut reader = csv::Reader::from_reader(input.as_bytes());
    let mut out = Vec::new();

    for (idx, record) in reader.deserialize::<SchoolRow>().enumerate() {
        let row_num = idx + 2; // 1-indexed, accounting for header line
        let raw = record?;

        let dbn = raw.dbn.trim().to_string();
        if dbn.is_empty() {
            return Err(DataError::MissingField {
                row: row_num,
                field: "dbn",
            });
        }

        let name = raw.name.trim().to_string();
        if name.is_empty() {
            return Err(DataError::MissingField {
                row: row_num,
                field: "name",
            });
        }

        if raw.district == 0 {
            return Err(DataError::InvalidDistrict {
                row: row_num,
                value: raw.district,
            });
        }

        let borough =
            raw.borough
                .trim()
                .parse::<Borough>()
                .map_err(|value| DataError::InvalidBorough {
                    row: row_num,
                    value,
                })?;

        let band =
            raw.band
                .trim()
                .parse::<SchoolBand>()
                .map_err(|value| DataError::InvalidBand {
                    row: row_num,
                    value,
                })?;

        if !(raw.lat.is_finite() && raw.lon.is_finite()) {
            return Err(DataError::InvalidCoordinates {
                row: row_num,
                lat: raw.lat,
                lon: raw.lon,
            });
        }

        if !(0.0..=1.0).contains(&raw.need_index) {
            return Err(DataError::InvalidNeedIndex {
                row: row_num,
                value: raw.need_index,
            });
        }

        out.push(School {
            dbn,
            name,
            district: raw.district,
            borough,
            band,
            lat: raw.lat,
            lon: raw.lon,
            enrolment: raw.enrolment,
            need_index: raw.need_index,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn vendored_schools_cover_all_five_boroughs_and_every_band() {
        // Load the embedded NYC school skeleton.
        let list = schools();

        // Sensible floor: NYC DOE has well over 1,500 schools across the five boroughs.
        assert!(
            list.len() >= 1500,
            "expected at least 1500 schools, got {}",
            list.len()
        );

        // Every school has a unique 6-character DBN, non-empty name, and positive district.
        let mut seen_dbns = HashSet::with_capacity(list.len());
        let mut seen_boroughs = HashSet::new();
        let mut seen_bands = HashSet::new();

        for school in list {
            assert_eq!(school.dbn.len(), 6, "unexpected DBN: {}", school.dbn);
            assert!(
                seen_dbns.insert(school.dbn.as_str()),
                "duplicate DBN: {}",
                school.dbn
            );
            assert!(!school.name.is_empty(), "blank name for DBN {}", school.dbn);
            assert!(school.district > 0, "zero district for DBN {}", school.dbn);
            seen_boroughs.insert(school.borough);
            seen_bands.insert(school.band);
        }

        // All five boroughs and all six grade bands are represented.
        for borough in Borough::ALL {
            assert!(
                seen_boroughs.contains(&borough),
                "borough {borough} missing from schools.csv"
            );
        }
        for band in SchoolBand::ALL {
            assert!(
                seen_bands.contains(&band),
                "band {band} missing from schools.csv"
            );
        }

        // Spot-check a well-known Manhattan elementary school (P.S. 015).
        let ps15 = list
            .iter()
            .find(|s| s.dbn == "01M015")
            .expect("P.S. 015 Roberto Clemente is present");
        assert_eq!(ps15.district, 1);
        assert_eq!(ps15.borough, Borough::Manhattan);
        assert_eq!(ps15.band, SchoolBand::Elementary);

        // P.S. 015 sits on the Lower East Side, and every school is in or near the city.
        assert!((ps15.lat - 40.722).abs() < 0.01 && (ps15.lon + 73.979).abs() < 0.01);
        assert!(list
            .iter()
            .all(|s| (40.4..41.0).contains(&s.lat) && (-74.3..-73.6).contains(&s.lon)));
    }

    macro_rules! header {
        () => {
            "dbn,name,district,borough,band,lat,lon,enrolment,need_index\n"
        };
    }

    #[test]
    fn malformed_school_rows_are_rejected() {
        let bad_borough = concat!(
            header!(),
            "01M015,P.S. 15,1,Z,elementary,40.7,-73.9,200,0.5\n"
        );
        assert!(matches!(
            parse_schools(bad_borough),
            Err(DataError::InvalidBorough { row: 2, .. })
        ));

        let bad_band = concat!(
            header!(),
            "01M015,P.S. 15,1,M,preschool,40.7,-73.9,200,0.5\n"
        );
        assert!(matches!(
            parse_schools(bad_band),
            Err(DataError::InvalidBand { row: 2, .. })
        ));

        let zero_district = concat!(
            header!(),
            "01M015,P.S. 15,0,M,elementary,40.7,-73.9,200,0.5\n"
        );
        assert!(matches!(
            parse_schools(zero_district),
            Err(DataError::InvalidDistrict { row: 2, value: 0 })
        ));

        let blank_dbn = concat!(header!(), ",P.S. 15,1,M,elementary,40.7,-73.9,200,0.5\n");
        assert!(matches!(
            parse_schools(blank_dbn),
            Err(DataError::MissingField {
                row: 2,
                field: "dbn"
            })
        ));

        let bad_need = concat!(
            header!(),
            "01M015,P.S. 15,1,M,elementary,40.7,-73.9,200,1.5\n"
        );
        assert!(matches!(
            parse_schools(bad_need),
            Err(DataError::InvalidNeedIndex { row: 2, .. })
        ));
    }
}
