//! What the feed knows about the market as it walks the calendar: every
//! teacher and posting so far, and which are still open.
//!
//! The same facts go into the graph day by day, so the matcher, reading
//! yesterday's graph, sees the market this state describes; a pair that
//! disagrees with it is a bug and fails the feed.

use std::collections::{BTreeMap, BTreeSet};

use gale_doe::DoeNodeKind;

use crate::dist::Status;
use crate::world::{SeedApplicant, SeedSchool, SeedVacancy, World};

/// An applicant in the feed: the seeded traits, plus whether she is still
/// looking and whether she has left the system.
#[derive(Debug, Clone)]
pub struct Teacher {
    pub seed: SeedApplicant,
    /// Looking for a position (`seeking` in the graph; absent means true).
    pub seeking: bool,
    /// Resigned or took the outside option: never in the market again.
    pub left: bool,
    /// `open_market = true` is set on her in the graph.
    pub open_market: bool,
}

impl Teacher {
    /* Getters */

    /// True if she works at a school now.
    pub fn is_employed(&self) -> bool {
        !self.left && self.seed.is_employed()
    }

    /// The school she works at now, by index.
    pub fn employer(&self) -> Option<usize> {
        self.seed.school.filter(|_| self.is_employed())
    }

    /// True if she is an appointed teacher who needs the Open Market window
    /// to transfer (no principal release).
    pub fn needs_window(&self) -> bool {
        self.is_employed() && self.seed.status == Status::OmtSeeking
    }
}

/// A vacancy, posted or waiting for its posting day.
#[derive(Debug, Clone)]
pub struct Posting {
    pub vacancy: SeedVacancy,
    /// Seats still open.
    pub open: u16,
    pub posted: bool,
    pub closed: bool,
}

impl Posting {
    /* Getters */

    /// True if the posting is up and has a seat.
    pub fn is_open(&self) -> bool {
        self.posted && !self.closed && self.open > 0
    }
}

/// The market so far.
#[derive(Debug, Clone)]
pub struct State<'w> {
    pub schools: &'w [SeedSchool],
    pub teachers: Vec<Teacher>,
    pub postings: Vec<Posting>,
    /// Vacancies per school so far, for the next id.
    pub per_school: Vec<usize>,
    /// `(teacher, posting)` pairs with an `application` event.
    pub applied: BTreeSet<(usize, usize)>,
    /// Every node declared in an earlier day file, with its kind.
    pub known: BTreeMap<String, DoeNodeKind>,
    teacher_at: BTreeMap<String, usize>,
    posting_at: BTreeMap<String, usize>,
}

impl<'w> State<'w> {
    /// The world before the feed's first day: nothing posted or declared yet.
    pub fn new(world: &'w World) -> Self {
        let mut state = Self {
            schools: &world.schools,
            teachers: Vec::new(),
            postings: Vec::new(),
            per_school: vec![0; world.schools.len()],
            applied: BTreeSet::new(),
            known: BTreeMap::new(),
            teacher_at: BTreeMap::new(),
            posting_at: BTreeMap::new(),
        };
        for a in &world.applicants {
            state.add_teacher(a.clone());
        }
        for v in &world.vacancies {
            state.per_school[v.school] += 1;
            state.add_posting(v.clone());
        }
        state
    }

    /* Getters */

    pub fn teacher(&self, id: &str) -> Option<usize> {
        self.teacher_at.get(id).copied()
    }

    pub fn posting(&self, id: &str) -> Option<usize> {
        self.posting_at.get(id).copied()
    }

    /// The school a posting is at.
    pub fn school_of(&self, posting: usize) -> &'w SeedSchool {
        &self.schools[self.postings[posting].vacancy.school]
    }

    /* Setters */

    pub fn add_teacher(&mut self, seed: SeedApplicant) -> usize {
        let k = self.teachers.len();
        self.teacher_at.insert(seed.id.clone(), k);
        self.teachers.push(Teacher {
            seed,
            seeking: true,
            left: false,
            open_market: false,
        });
        k
    }

    /// Add a vacancy, not yet posted.
    pub fn add_posting(&mut self, vacancy: SeedVacancy) -> usize {
        let k = self.postings.len();
        self.posting_at.insert(vacancy.id.clone(), k);
        self.postings.push(Posting {
            open: vacancy.seats,
            vacancy,
            posted: false,
            closed: false,
        });
        k
    }
}
