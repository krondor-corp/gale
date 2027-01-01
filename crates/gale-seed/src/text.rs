//! Template text: applicant statements, school needs and vacancy descriptions.
//!
//! Each text is a small sentence grammar: fixed slots, each filled by picking
//! one phrasing from the `text` stream and substituting the entity's traits.
//! No language model is involved; the same seed gives the same words.

use gale_doe::data::SchoolBand;

use crate::dist::{CertArea, Lang, Level, Status};
use crate::rng::Stream;
use crate::rows::borough_name as vocab_borough_name;
use crate::world::{SeedApplicant, SeedSchool, SeedVacancy, World};

/// Fill in every school's need, vacancy's description and applicant's
/// statement, in that order.
pub fn fill(world: &mut World, rng: &mut Stream) {
    for i in 0..world.schools.len() {
        let posted: Vec<&SeedVacancy> = world.vacancies.iter().filter(|v| v.school == i).collect();
        world.schools[i].need = school_need(&world.schools[i], &posted, rng);
    }
    for v in &mut world.vacancies {
        v.description = vacancy_description(v, &world.schools[v.school], rng);
    }
    for a in &mut world.applicants {
        a.statement = applicant_statement(a, rng);
    }
}

fn applicant_statement(a: &SeedApplicant, rng: &mut Stream) -> String {
    let area = a.primary().area.phrase();
    let opener = match a.status {
        Status::NewHire => pick(
            rng,
            &[
                "I am a new teacher certified in {area}.",
                "I recently completed my certification in {area} and am ready for my own classroom.",
                "As a newly certified {area} teacher, I am eager to join a New York City school.",
            ],
        ),
        Status::ExcessedAtr => pick(
            rng,
            &[
                "After {years} years teaching {area}, my position was excessed and I am looking for a new school community.",
                "I am a {area} teacher with {years} years in the system, currently in the Absent Teacher Reserve.",
            ],
        ),
        Status::CurrentDoe | Status::OmtSeeking => pick(
            rng,
            &[
                "I have taught {area} in New York City public schools for {years} years.",
                "With {years} years of {area} teaching behind me, I am looking for my next school.",
                "I am a {area} teacher with {years} years of classroom experience in the DOE.",
            ],
        ),
    };
    let practice = pick(rng, practice_for(a.primary().area));
    let language = match (a.language, a.bilingual_ext.is_some()) {
        (Some(lang), true) => pick(
            rng,
            &[
                "I hold a bilingual extension and teach comfortably in {lang}.",
                "I am certified to teach bilingual classes in {lang}.",
            ],
        )
        .replace("{lang}", lang_name(lang)),
        (Some(lang), false) => pick(
            rng,
            &[
                "I speak {lang} with families and students.",
                "I also speak {lang}, which helps me connect with families.",
            ],
        )
        .replace("{lang}", lang_name(lang)),
        (None, _) => String::new(),
    };
    let place = pick(
        rng,
        &[
            "I live in {borough} and would love to teach close to home.",
            "I am open to schools across the city, especially in {borough}.",
            "My home is in {borough}.",
        ],
    )
    .replace("{borough}", vocab_borough_name(a.home.borough));

    join(&[
        opener
            .replace("{area}", area)
            .replace("{years}", &a.seniority.to_string()),
        practice.to_string(),
        language,
        place,
    ])
}

fn school_need(s: &SeedSchool, posted: &[&SeedVacancy], rng: &mut Stream) -> String {
    let sch = s.school;
    let intro = pick(
        rng,
        &[
            "{name} serves about {enrolment} students in {grades} in {borough}.",
            "{name} is a District {district} school in {borough} with roughly {enrolment} students in {grades}.",
        ],
    )
    .replace("{name}", &sch.name)
    .replace("{grades}", band_grades(sch.band))
    .replace("{borough}", vocab_borough_name(sch.borough))
    .replace("{district}", &sch.district.to_string())
    .replace("{enrolment}", &sch.enrolment.to_string());
    let need = if s.hard_to_staff {
        pick(
            rng,
            &[
                "Most of our families face economic hardship, and we look for teachers who stay.",
                "We are a high-need school that values persistence and strong relationships with families.",
            ],
        )
    } else {
        pick(
            rng,
            &[
                "We value collaboration across grade teams.",
                "Our staff plans together and shares practice weekly.",
            ],
        )
    };
    let mut areas: Vec<CertArea> = posted.iter().map(|v| v.area).collect();
    areas.sort();
    areas.dedup();
    let hiring = if areas.is_empty() {
        String::new()
    } else {
        let list: Vec<&str> = areas.iter().map(|a| a.phrase()).collect();
        pick(
            rng,
            &[
                "This year we are hiring in {areas}.",
                "We need teachers in {areas}.",
            ],
        )
        .replace("{areas}", &list.join(", "))
    };
    let bilingual = posted
        .iter()
        .find_map(|v| v.bilingual)
        .map(|lang| format!("We run a {} bilingual program.", lang_name(lang)))
        .unwrap_or_default();
    join(&[intro, need.to_string(), hiring, bilingual])
}

fn vacancy_description(v: &SeedVacancy, s: &SeedSchool, rng: &mut Stream) -> String {
    let setting = match v.setting.as_str() {
        "ict" => "an integrated co-teaching (ICT)",
        _ => "a general education",
    };
    let bilingual = v
        .bilingual
        .map(|l| format!(" bilingual {}", lang_name(l)))
        .unwrap_or_default();
    let role = pick(
        rng,
        &[
            "{school} seeks a {area} teacher for {setting}{bilingual} class, grades {grades}.",
            "Open position at {school}: {area} teacher for {setting}{bilingual} class in grades {grades}.",
        ],
    )
    .replace("{school}", &s.school.name)
    .replace("{bilingual}", &bilingual)
    .replace("{setting}", setting)
    .replace("{area}", v.area.phrase())
    .replace("{grades}", &v.grade_span);
    let requirement = format!(
        "Requires a valid NYSED certificate for the {} license.",
        v.license.as_str()
    );
    let level = match v.level {
        Level::Elementary => "young learners",
        Level::Middle => "middle schoolers",
        Level::High => "high school students",
    };
    let hook = pick(
        rng,
        &[
            "We want someone who loves working with {level}.",
            "The right candidate builds routines that help {level} thrive.",
        ],
    )
    .replace("{level}", level);
    let seats = if v.seats > 1 {
        format!("{} positions are open.", v.seats)
    } else {
        String::new()
    };
    join(&[role, requirement, hook, seats])
}

fn practice_for(area: CertArea) -> &'static [&'static str] {
    match area {
        CertArea::Childhood => &[
            "I build literacy and number sense through small-group work.",
            "My classroom runs on routines, read-alouds and hands-on math.",
        ],
        CertArea::Ela => &[
            "I teach writing as a process and use novels students choose.",
            "Close reading and student discussion are at the center of my lessons.",
        ],
        CertArea::Math => &[
            "I teach algebra through problem solving and student explanation.",
            "I use puzzles and real data so students see why mathematics matters.",
        ],
        CertArea::Swd => &[
            "I write clear IEP goals and adapt every lesson to how each student learns.",
            "I have co-taught in ICT classrooms and value strong partnerships with general education teachers.",
        ],
        CertArea::Science => &[
            "My students learn science through labs, inquiry and fieldwork.",
            "I prepare students for Regents exams with hands-on experiments.",
        ],
        CertArea::Tesol => &[
            "I support multilingual learners with scaffolds and language-rich instruction.",
            "I help newcomers build academic English while honoring their home languages.",
        ],
        CertArea::SocialStudies => &[
            "I teach history through primary sources and debate.",
            "Civics projects connect my students to their own neighborhoods.",
        ],
        CertArea::Other => &[
            "I bring movement, art and music into students' school day.",
            "I run electives and after-school programs that keep students engaged.",
        ],
    }
}

fn band_grades(band: SchoolBand) -> &'static str {
    match band {
        SchoolBand::Elementary => "the elementary grades",
        SchoolBand::Middle => "the middle grades",
        SchoolBand::High => "grades 9 to 12",
        SchoolBand::K8 => "grades K to 8",
        SchoolBand::Grades6To12 => "grades 6 to 12",
        SchoolBand::K12 => "grades K to 12",
    }
}

fn lang_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Spanish",
        Lang::Zh => "Mandarin",
    }
}

fn pick(rng: &mut Stream, options: &[&'static str]) -> String {
    rng.pick(options).to_string()
}

fn join(sentences: &[String]) -> String {
    sentences
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}
