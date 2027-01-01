//! The generated world: schools sampled from the vendored skeleton, the
//! vacancies they post, and the applicants who apply.
//!
//! Generation runs in a fixed order, each step drawing only from its own
//! named [`Stream`]s: schools, vacancies, applicants, then template text.

mod applicants;
mod schools;
mod vacancies;

pub(crate) use applicants::{draw_newcomer, Streams};
pub(crate) use vacancies::Poster;

use chrono::NaiveDate;
use gale_doe::data::{Borough, School, SchoolBand};
use gale_doe::{InstructionalSetting, LicenseArea, Subject};

use crate::dist::{CertArea, CertType, Clearance, Dist, Lang, Level, Status};
use crate::error::SeedError;
use crate::rng::Stream;
use crate::rows::RowSet;
use crate::text;

/// How many times an entity is redrawn before generation gives up.
pub const MAX_ATTEMPTS: usize = 100;

/// The `--asof` date used when none is given.
pub const DEFAULT_ASOF: &str = "2026-06-01";

/// What to generate: the CLI's `gale seed world` arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedConfig {
    pub seed: u64,
    pub applicants: usize,
    /// Number of schools; defaults to one per `applicants_per_school` applicants.
    pub schools: Option<usize>,
    /// The day the world describes. Every date derives from it.
    pub asof: NaiveDate,
}

/// A generated hiring world.
#[derive(Debug, Clone)]
pub struct World {
    pub config: SeedConfig,
    pub schools: Vec<SeedSchool>,
    pub vacancies: Vec<SeedVacancy>,
    pub applicants: Vec<SeedApplicant>,
}

/// A school sampled from `data/nyc/schools.csv`.
#[derive(Debug, Clone)]
pub struct SeedSchool {
    /// External id, `sch:<dbn>`.
    pub id: String,
    pub school: &'static School,
    pub hard_to_staff: bool,
    /// Template text: what the school says it needs.
    pub need: String,
}

/// An open vacancy at one of the world's schools.
#[derive(Debug, Clone)]
pub struct SeedVacancy {
    /// External id, `vac:<dbn>:<n>`.
    pub id: String,
    /// Index into [`World::schools`].
    pub school: usize,
    pub area: CertArea,
    pub license: LicenseArea,
    pub subject: Subject,
    pub level: Level,
    /// Grades taught, the level's span from the distributions.
    pub grade_span: String,
    pub setting: InstructionalSetting,
    pub bilingual: Option<Lang>,
    pub seats: u16,
    pub posting_start: NaiveDate,
    pub posting_end: NaiveDate,
    /// Template text describing the vacancy.
    pub description: String,
}

/// A certificate an applicant holds.
#[derive(Debug, Clone)]
pub struct SeedCert {
    pub area: CertArea,
    pub code: String,
    pub license: LicenseArea,
    pub levels: Vec<Level>,
    pub cert_type: CertType,
    pub issued_on: NaiveDate,
    pub expires_on: Option<NaiveDate>,
}

impl SeedCert {
    /* Getters */

    /// True if the certificate has an expiry date before `asof`.
    pub fn is_expired(&self, asof: NaiveDate) -> bool {
        self.expires_on.is_some_and(|e| e < asof)
    }
}

/// Where an applicant lives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Home {
    pub district: u8,
    pub borough: Borough,
    pub lat: f64,
    pub lon: f64,
}

/// An applicant in the hiring pool.
#[derive(Debug, Clone)]
pub struct SeedApplicant {
    /// External id, `app:<nnnnn>`.
    pub id: String,
    pub status: Status,
    pub clearance: Clearance,
    /// Citywide seniority in years (0 for new hires).
    pub seniority: u32,
    pub tenured: bool,
    /// Primary certificate first.
    pub certs: Vec<SeedCert>,
    pub language: Option<Lang>,
    /// Issue date of the Bilingual Education Extension (7093), if held.
    pub bilingual_ext: Option<NaiveDate>,
    pub home: Home,
    pub preferred_band: SchoolBand,
    /// Index into [`World::schools`]: the current school of a DOE teacher, or
    /// the former school of an excessed one.
    pub school: Option<usize>,
    /// Template text: the applicant's statement.
    pub statement: String,
}

impl SeedApplicant {
    /* Getters */

    /// The certificate drawn first, which sets the applicant's area.
    pub fn primary(&self) -> &SeedCert {
        &self.certs[0]
    }

    /// True if the applicant is appointed at their school today.
    pub fn is_employed(&self) -> bool {
        matches!(self.status, Status::CurrentDoe | Status::OmtSeeking)
    }
}

/// The levels a school band hires for.
pub fn levels_of(band: SchoolBand) -> &'static [Level] {
    match band {
        SchoolBand::Elementary => &[Level::Elementary],
        SchoolBand::Middle => &[Level::Middle],
        SchoolBand::High => &[Level::High],
        SchoolBand::K8 => &[Level::Elementary, Level::Middle],
        SchoolBand::Grades6To12 => &[Level::Middle, Level::High],
        SchoolBand::K12 => &[Level::Elementary, Level::Middle, Level::High],
    }
}

/// The school band named like a level (`elementary`, `middle`, `high`).
pub fn band_of(level: Level) -> SchoolBand {
    match level {
        Level::Elementary => SchoolBand::Elementary,
        Level::Middle => SchoolBand::Middle,
        Level::High => SchoolBand::High,
    }
}

/// Generate a world from `config` and the distributions in `dist`.
pub fn generate_with(config: &SeedConfig, dist: &Dist) -> Result<World, SeedError> {
    if config.applicants == 0 {
        return Err(SeedError::NoApplicants);
    }
    let seed = config.seed;

    let schools = schools::draw(config, dist, &mut Stream::new(seed, "schools"))?;
    let vacancies = vacancies::draw(config, dist, &schools, &mut Stream::new(seed, "vacancies"))?;
    let applicants = applicants::draw(
        config,
        dist,
        &schools,
        &mut applicants::Streams {
            applicants: Stream::new(seed, "applicants"),
            certs: Stream::new(seed, "certs"),
            home: Stream::new(seed, "home"),
        },
    )?;

    let mut world = World {
        config: config.clone(),
        schools,
        vacancies,
        applicants,
    };
    text::fill(&mut world, &mut Stream::new(seed, "text"));
    Ok(world)
}

/// Draw an entity until its rows pass DOE validation, up to [`MAX_ATTEMPTS`].
fn redraw<T>(
    entity: impl Fn() -> String,
    mut draw: impl FnMut() -> T,
    rows: impl Fn(&T) -> RowSet,
) -> Result<T, SeedError> {
    let mut reason = String::new();
    for _ in 0..MAX_ATTEMPTS {
        let candidate = draw();
        match rows(&candidate).validate() {
            Ok(()) => return Ok(candidate),
            Err(e) => reason = e,
        }
    }
    Err(SeedError::Redraw {
        entity: entity(),
        attempts: MAX_ATTEMPTS,
        reason,
    })
}
