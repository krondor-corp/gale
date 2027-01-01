//! The real NYC school list, embedded from `data/nyc/schools.csv`.
//!
//! Parsed here rather than through `gale_doe::data` so the crate has no path
//! to `gale-store` and its bundled SQLite, which does not build for
//! `wasm32-unknown-unknown`.

use std::sync::OnceLock;

use super::model::Band;

const SCHOOLS_CSV: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/nyc/schools.csv"
));

/// One of the five boroughs, keyed by the DBN letter in the CSV.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Borough {
    Manhattan,
    Bronx,
    Brooklyn,
    Queens,
    StatenIsland,
}

impl Borough {
    pub(crate) const ALL: [Self; 5] = [
        Self::Manhattan,
        Self::Bronx,
        Self::Brooklyn,
        Self::Queens,
        Self::StatenIsland,
    ];

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "M" => Some(Self::Manhattan),
            "X" => Some(Self::Bronx),
            "K" => Some(Self::Brooklyn),
            "Q" => Some(Self::Queens),
            "R" => Some(Self::StatenIsland),
            _ => None,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Manhattan => "manhattan",
            Self::Bronx => "bronx",
            Self::Brooklyn => "brooklyn",
            Self::Queens => "queens",
            Self::StatenIsland => "staten_island",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Manhattan => "Manhattan",
            Self::Bronx => "Bronx",
            Self::Brooklyn => "Brooklyn",
            Self::Queens => "Queens",
            Self::StatenIsland => "Staten Island",
        }
    }
}

/// A school from the vendored list that the simulator can sample.
#[derive(Debug)]
pub(crate) struct RealSchool {
    pub(crate) dbn: &'static str,
    pub(crate) name: &'static str,
    pub(crate) borough: Borough,
    pub(crate) band: Band,
}

/// Schools with an elementary or secondary band, in file order. As in the
/// prototype, `k12` schools are left out: they fit neither band.
pub(crate) fn real_schools() -> &'static [RealSchool] {
    static CACHE: OnceLock<Vec<RealSchool>> = OnceLock::new();
    CACHE.get_or_init(|| SCHOOLS_CSV.lines().skip(1).filter_map(parse_line).collect())
}

/// Parses `dbn,name,district,borough,band`. Names may be quoted and hold
/// commas, so the last three fields are split off from the right.
fn parse_line(line: &'static str) -> Option<RealSchool> {
    // Columns: dbn,name,district,borough,band,lat,lon,enrolment,need_index.
    // Names may hold commas, so split from the right and drop the four
    // trailing numeric columns (only dbn, name, borough and band are used).
    let mut fields = line.rsplitn(8, ',');
    for _ in 0..4 {
        fields.next()?;
    }
    let band = match fields.next()? {
        "elementary" | "k8" => Band::Elem,
        "middle" | "high" | "6-12" => Band::Secondary,
        _ => return None,
    };
    let borough = Borough::from_code(fields.next()?)?;
    let _district = fields.next()?;
    let (dbn, name) = fields.next()?.split_once(',')?;
    Some(RealSchool {
        dbn,
        name: name.trim_matches('"'),
        borough,
        band,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_list_keeps_banded_schools_and_unquotes_names() {
        let schools = real_schools();

        // 739 elementary + 240 k8 + 281 middle + 417 high + 113 6-12; k12 is dropped.
        assert_eq!(schools.len(), 1_790);

        let clemente = &schools[0];
        assert_eq!(clemente.dbn, "01M015");
        assert_eq!(clemente.name, "P.S. 015 Roberto Clemente");
        assert_eq!(clemente.borough, Borough::Manhattan);
        assert_eq!(clemente.band, Band::Elem);

        let east_side = schools.iter().find(|s| s.dbn == "02M267").unwrap();
        assert_eq!(east_side.name, "East Side Elementary School, PS 267");
    }

    #[test]
    fn every_borough_has_schools_to_sample() {
        for borough in Borough::ALL {
            assert!(real_schools().iter().any(|s| s.borough == borough));
        }
    }
}
