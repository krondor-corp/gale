//! Domain entities and hard eligibility filter for the synthetic NYC DOE world.

use gale_doe::data::Borough;

/// Classroom license certificates modeled in the synthetic world.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Cert {
    Childhood1to6,
    Ela7to12,
    Math7to12,
    Bio7to12,
    SocStudies7to12,
    Swd1to6,
    Swd7to12,
    Tesol,
    PhysEd,
}

impl Cert {
    pub(crate) fn band(self) -> Band {
        match self {
            Self::Childhood1to6 | Self::Swd1to6 => Band::Elem,
            Self::Tesol | Self::PhysEd => Band::Any,
            Self::Ela7to12
            | Self::Math7to12
            | Self::Bio7to12
            | Self::SocStudies7to12
            | Self::Swd7to12 => Band::Secondary,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Childhood1to6 => "Childhood 1–6",
            Self::Ela7to12 => "ELA 7–12",
            Self::Math7to12 => "Math 7–12",
            Self::Bio7to12 => "Biology 7–12",
            Self::SocStudies7to12 => "Soc. Studies 7–12",
            Self::Swd1to6 => "SWD 1–6",
            Self::Swd7to12 => "SWD 7–12",
            Self::Tesol => "TESOL",
            Self::PhysEd => "Physical Ed",
        }
    }
}

/// Broad school grade band used by eligibility and applicant preference scoring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Band {
    Elem,
    Secondary,
    Any,
}

/// Applicant hiring status.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Status {
    NewHire,
    Transfer,
    Excessed,
}

impl Status {
    pub(crate) const ALL: [Self; 3] = [Self::NewHire, Self::Transfer, Self::Excessed];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::NewHire => "new_hire",
            Self::Transfer => "transfer",
            Self::Excessed => "excessed",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NewHire => "New hire",
            Self::Transfer => "Open Market transfer",
            Self::Excessed => "Excessed (ATR)",
        }
    }
}

/// Kind of vacancy seat. ICT (integrated co-teaching) accepts either content or SWD.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Seat {
    Plain(Cert),
    IctMath,
    Bilingual(Cert),
}

impl Seat {
    pub(crate) fn accepts(self, applicant: &Applicant) -> bool {
        match self {
            Self::Plain(c) => applicant.certs.contains(&c),
            Self::IctMath => {
                applicant.certs.contains(&Cert::Math7to12)
                    || applicant.certs.contains(&Cert::Swd7to12)
            }
            Self::Bilingual(c) => applicant.certs.contains(&c) && applicant.bilingual_ext,
        }
    }

    pub(crate) fn band(self) -> Band {
        match self {
            Self::Plain(c) | Self::Bilingual(c) => c.band(),
            Self::IctMath => Band::Secondary,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Plain(Cert::Childhood1to6) => "childhood_1_6",
            Self::Plain(Cert::Swd1to6) => "swd_1_6",
            Self::Plain(Cert::Swd7to12) => "swd_7_12",
            Self::Plain(Cert::Tesol) => "tesol",
            Self::Plain(Cert::PhysEd) => "phys_ed",
            Self::Plain(Cert::Bio7to12) => "bio_7_12",
            Self::Plain(Cert::Math7to12) => "math_7_12",
            Self::Plain(Cert::Ela7to12) => "ela_7_12",
            Self::Plain(Cert::SocStudies7to12) => "soc_studies_7_12",
            Self::IctMath => "ict_math",
            Self::Bilingual(Cert::Childhood1to6) => "bilingual_childhood",
            Self::Bilingual(Cert::SocStudies7to12) => "bilingual_soc_studies",
            Self::Bilingual(_) => "bilingual_other",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Plain(c) => c.label(),
            Self::IctMath => "ICT Math (Math or SWD)",
            Self::Bilingual(Cert::Childhood1to6) => "Bilingual Childhood",
            Self::Bilingual(Cert::SocStudies7to12) => "Bilingual Soc. St.",
            Self::Bilingual(_) => "Bilingual",
        }
    }
}

pub(crate) fn borough_label(b: Borough) -> &'static str {
    match b {
        Borough::Manhattan => "Manhattan",
        Borough::Bronx => "Bronx",
        Borough::Brooklyn => "Brooklyn",
        Borough::Queens => "Queens",
        Borough::StatenIsland => "Staten Island",
    }
}

pub(crate) fn borough_key(b: Borough) -> &'static str {
    match b {
        Borough::Manhattan => "manhattan",
        Borough::Bronx => "bronx",
        Borough::Brooklyn => "brooklyn",
        Borough::Queens => "queens",
        Borough::StatenIsland => "staten_island",
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Applicant {
    pub(crate) id: String,
    pub(crate) certs: Vec<Cert>,
    pub(crate) cert_valid: bool,
    pub(crate) cleared: bool,
    pub(crate) bilingual_ext: bool,
    pub(crate) status: Status,
    pub(crate) home: Borough,
    pub(crate) years: u32,
    pub(crate) wants_band: Band,
}

#[derive(Debug, Clone)]
pub(crate) struct SimSchool {
    pub(crate) dbn: String,
    pub(crate) name: String,
    pub(crate) borough: Borough,
    pub(crate) band: Band,
    pub(crate) hard_to_staff: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Vacancy {
    pub(crate) id: String,
    pub(crate) school: usize,
    pub(crate) seat: Seat,
    pub(crate) seats: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ineligible {
    NoCert,
    CertExpired,
    NotCleared,
    WrongBand,
}

pub(crate) fn eligible(a: &Applicant, v: &Vacancy, s: &SimSchool) -> Result<(), Ineligible> {
    if !a.cleared {
        return Err(Ineligible::NotCleared);
    }
    if !a.cert_valid {
        return Err(Ineligible::CertExpired);
    }
    if !v.seat.accepts(a) {
        return Err(Ineligible::NoCert);
    }
    if v.seat.band() != Band::Any && s.band != Band::Any && v.seat.band() != s.band {
        return Err(Ineligible::WrongBand);
    }
    Ok(())
}
