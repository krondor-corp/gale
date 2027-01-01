//! gale-sim: a throwaway prototype of gale's matching on mock NYC DOE data.
//! Many-to-one deferred acceptance (applicants <-> vacancies with seats),
//! hard eligibility filter, scored preferences, stability check, and a
//! comparison of applicant- vs school-proposing outcomes.
//!
//! cargo run --release -- [--n 50] [--seed 7] [--verbose]

use std::collections::{HashMap, VecDeque};
use std::fmt;

// ---------- rng (splitmix64, no deps) ----------
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
    fn weighted<T: Copy>(&mut self, xs: &[(T, u32)]) -> T {
        let total: u32 = xs.iter().map(|x| x.1).sum();
        let mut r = self.below(total as usize) as u32;
        for &(x, w) in xs {
            if r < w {
                return x;
            }
            r -= w;
        }
        xs[0].0
    }
}

// ---------- domain ----------
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Cert {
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
    fn band(self) -> Band {
        match self {
            Cert::Childhood1to6 | Cert::Swd1to6 => Band::Elem,
            Cert::Tesol | Cert::PhysEd => Band::Any,
            _ => Band::Secondary,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Band {
    Elem,
    Secondary,
    Any,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Boro {
    Manhattan,
    Bronx,
    Brooklyn,
    Queens,
    StatenIsland,
}
const BOROS: [Boro; 5] = [Boro::Manhattan, Boro::Bronx, Boro::Brooklyn, Boro::Queens, Boro::StatenIsland];
impl Boro {
    fn code(self) -> char {
        match self {
            Boro::Manhattan => 'M',
            Boro::Bronx => 'X',
            Boro::Brooklyn => 'K',
            Boro::Queens => 'Q',
            Boro::StatenIsland => 'R',
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    NewHire,
    Transfer, // Open Market Transfer
    Excessed, // ATR / excessed: priority placement
}

/// Kind of seat. ICT = integrated co-teaching: content or SWD cert accepted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Seat {
    Plain(Cert),
    IctMath, // Math 7-12 or SWD 7-12
    Bilingual(Cert),
}
impl Seat {
    fn accepts(self, a: &Applicant) -> bool {
        match self {
            Seat::Plain(c) => a.certs.contains(&c),
            Seat::IctMath => a.certs.contains(&Cert::Math7to12) || a.certs.contains(&Cert::Swd7to12),
            Seat::Bilingual(c) => a.certs.contains(&c) && a.bilingual_ext,
        }
    }
    fn band(self) -> Band {
        match self {
            Seat::Plain(c) | Seat::Bilingual(c) => c.band(),
            Seat::IctMath => Band::Secondary,
        }
    }
}

struct Applicant {
    id: String,
    certs: Vec<Cert>,
    cert_valid: bool, // false = Initial cert expired
    cleared: bool,    // fingerprint clearance
    bilingual_ext: bool,
    status: Status,
    home: Boro,
    years: u32,
    wants_band: Band,
}

struct School {
    dbn: String,
    boro: Boro,
    band: Band,
    hard_to_staff: bool,
}

struct Vacancy {
    id: String,
    school: usize,
    seat: Seat,
    seats: u32,
}

#[derive(Debug)]
enum Ineligible {
    NoCert,
    CertExpired,
    NotCleared,
    WrongBand,
}

fn eligible(a: &Applicant, v: &Vacancy, s: &School) -> Result<(), Ineligible> {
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

// ---------- mock data ----------
fn load_schools(path: &str) -> Vec<(String, Boro, Band)> {
    let Ok(t) = std::fs::read_to_string(path) else { return Vec::new() };
    t.lines().skip(1).filter_map(|l| {
        let f: Vec<&str> = l.rsplitn(4, ',').collect(); // band, borough, district, dbn+name
        let band = match f[0] { "elementary" | "k8" => Band::Elem, "middle" | "high" | "6-12" => Band::Secondary, _ => return None };
        let boro = match f[1] { "M" => Boro::Manhattan, "X" => Boro::Bronx, "K" => Boro::Brooklyn, "Q" => Boro::Queens, "R" => Boro::StatenIsland, _ => return None };
        Some((f[3].split(',').next()?.to_string(), boro, band))
    }).collect()
}

fn gen(n: usize, rng: &mut Rng, real: &[(String, Boro, Band)]) -> (Vec<Applicant>, Vec<School>, Vec<Vacancy>) {
    // Supply skews to common branch / ELA / social studies; demand skews to
    // SWD, bilingual, math, science: the shortage areas.
    let supply = [
        (Cert::Childhood1to6, 26),
        (Cert::Ela7to12, 14),
        (Cert::SocStudies7to12, 13),
        (Cert::Math7to12, 9),
        (Cert::Bio7to12, 7),
        (Cert::Swd1to6, 8),
        (Cert::Swd7to12, 7),
        (Cert::Tesol, 6),
        (Cert::PhysEd, 10),
    ];
    let mut apps = Vec::new();
    for i in 0..n {
        let c1 = rng.weighted(&supply);
        let mut certs = vec![c1];
        if rng.chance(0.3) {
            let c2 = rng.weighted(&supply);
            if c2 != c1 {
                certs.push(c2);
            }
        }
        let status = rng.weighted(&[(Status::NewHire, 60), (Status::Transfer, 30), (Status::Excessed, 10)]);
        let years = match status {
            Status::NewHire => 0,
            _ => 1 + rng.below(20) as u32,
        };
        apps.push(Applicant {
            id: format!("A{:03}", i + 1),
            wants_band: if certs.iter().all(|c| c.band() == Band::Elem) {
                Band::Elem
            } else if certs.iter().all(|c| c.band() == Band::Secondary) {
                Band::Secondary
            } else {
                Band::Any
            },
            certs,
            cert_valid: !(status == Status::NewHire && rng.chance(0.08)),
            cleared: rng.chance(0.94),
            bilingual_ext: rng.chance(0.15),
            status,
            home: *rng.pick(&BOROS),
            years,
        });
    }

    let n_schools = (n / 5).max(3);
    let mut schools = Vec::new();
    let mut vacs = Vec::new();
    let mut seats_total = 0usize;
    let target_seats = n * 4 / 5; // fewer seats than applicants
    for i in 0..n_schools {
        let boro = *rng.weighted(&[(&Boro::Brooklyn, 30), (&Boro::Bronx, 24), (&Boro::Queens, 24), (&Boro::Manhattan, 16), (&Boro::StatenIsland, 6)]);
        let band = if rng.chance(0.5) { Band::Elem } else { Band::Secondary };
        let district = match boro {
            Boro::Manhattan => 1 + rng.below(6),
            Boro::Bronx => 7 + rng.below(6),
            Boro::Brooklyn => 13 + rng.below(11),
            Boro::Queens => 24 + rng.below(6),
            Boro::StatenIsland => 31,
        };
        let (dbn, boro, band) = if real.is_empty() { (format!("{:02}{}{:03}", district, boro.code(), 10 + rng.below(890)), boro, band) } else { real[rng.below(real.len())].clone() };
        schools.push(School {
            dbn,
            boro,
            band,
            hard_to_staff: matches!(boro, Boro::Bronx) && rng.chance(0.6) || rng.chance(0.15),
        });
        let k = 1 + rng.below(3);
        for j in 0..k {
            if seats_total >= target_seats && i > 0 {
                break;
            }
            let seat = match band {
                Band::Elem => *rng.pick(&[
                    Seat::Plain(Cert::Childhood1to6),
                    Seat::Plain(Cert::Childhood1to6),
                    Seat::Plain(Cert::Swd1to6),
                    Seat::Plain(Cert::Swd1to6),
                    Seat::Bilingual(Cert::Childhood1to6),
                    Seat::Plain(Cert::Tesol),
                    Seat::Plain(Cert::PhysEd),
                ]),
                _ => *rng.pick(&[
                    Seat::Plain(Cert::Math7to12),
                    Seat::IctMath,
                    Seat::Plain(Cert::Bio7to12),
                    Seat::Plain(Cert::Bio7to12),
                    Seat::Plain(Cert::Swd7to12),
                    Seat::Plain(Cert::Ela7to12),
                    Seat::Bilingual(Cert::SocStudies7to12),
                    Seat::Plain(Cert::Tesol),
                ]),
            };
            let seats = 1 + rng.below(2) as u32;
            seats_total += seats as usize;
            vacs.push(Vacancy { id: format!("{}-{}", schools[i].dbn, j + 1), school: i, seat, seats });
        }
    }
    (apps, schools, vacs)
}

// ---------- preferences ----------
struct Prefs {
    app: Vec<Vec<usize>>, // applicant -> vacancies, best first
    vac: Vec<Vec<usize>>, // vacancy -> applicants, best first
}

fn build_prefs(apps: &[Applicant], schools: &[School], vacs: &[Vacancy], rng: &mut Rng, list_len: usize, hts_bonus: f64) -> Prefs {
    let mut app_scores: Vec<Vec<(usize, f64)>> = vec![Vec::new(); apps.len()];
    let mut vac_scores: Vec<Vec<(usize, f64)>> = vec![Vec::new(); vacs.len()];
    for (ai, a) in apps.iter().enumerate() {
        for (vi, v) in vacs.iter().enumerate() {
            let s = &schools[v.school];
            if eligible(a, v, s).is_err() {
                continue;
            }
            // applicant side: near home, right band, avoid hard-to-staff (mildly)
            let mut sa = rng.f() * 2.0;
            if s.boro == a.home {
                sa += 3.0;
            }
            if a.wants_band == Band::Any || a.wants_band == s.band {
                sa += 1.0;
            }
            if s.hard_to_staff {
                sa += hts_bonus - 1.0;
            }
            app_scores[ai].push((vi, sa));
            // school side: experience, bilingual, excessed priority
            let mut sv = rng.f() * 2.0 + (a.years.min(10) as f64) * 0.25;
            if a.bilingual_ext {
                sv += 1.0;
            }
            if a.status == Status::Excessed {
                sv += 2.0;
            }
            if a.certs.len() > 1 {
                sv += 0.5;
            }
            vac_scores[vi].push((ai, sv));
        }
    }
    let rank = |mut xs: Vec<(usize, f64)>| {
        xs.sort_by(|x, y| y.1.total_cmp(&x.1));
        xs.truncate(list_len);
        xs.into_iter().map(|x| x.0).collect::<Vec<_>>()
    };
    let app: Vec<Vec<usize>> = app_scores.into_iter().map(rank).collect();
    // Lists must be mutual: a vacancy only ranks applicants that listed it.
    let mut listed = vec![vec![false; vacs.len()]; apps.len()];
    for (ai, l) in app.iter().enumerate() {
        for &vi in l {
            listed[ai][vi] = true;
        }
    }
    let vac = vac_scores
        .into_iter()
        .enumerate()
        .map(|(vi, xs)| rank(xs.into_iter().filter(|&(ai, _)| listed[ai][vi]).collect()))
        .collect();
    Prefs { app, vac }
}

// ---------- engine ----------
type Matching = Vec<Option<usize>>; // applicant -> vacancy

fn rank_of(list: &[usize]) -> HashMap<usize, usize> {
    list.iter().enumerate().map(|(r, &x)| (x, r)).collect()
}

fn da_applicants(p: &Prefs, cap: &[u32]) -> (Matching, usize) {
    let vrank: Vec<_> = p.vac.iter().map(|l| rank_of(l)).collect();
    let mut next = vec![0usize; p.app.len()];
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); cap.len()];
    let mut free: VecDeque<usize> = (0..p.app.len()).collect();
    let mut proposals = 0;
    while let Some(a) = free.pop_front() {
        let Some(&v) = p.app[a].get(next[a]) else { continue };
        next[a] += 1;
        proposals += 1;
        let Some(&r) = vrank[v].get(&a) else {
            free.push_back(a);
            continue;
        };
        held[v].push(a);
        if held[v].len() as u32 > cap[v] {
            let worst = *held[v].iter().max_by_key(|x| vrank[v][x]).unwrap();
            held[v].retain(|&x| x != worst);
            free.push_back(worst);
        }
        let _ = r;
    }
    let mut m = vec![None; p.app.len()];
    for (v, hs) in held.iter().enumerate() {
        for &a in hs {
            m[a] = Some(v);
        }
    }
    (m, proposals)
}

fn da_vacancies(p: &Prefs, cap: &[u32]) -> (Matching, usize) {
    let arank: Vec<_> = p.app.iter().map(|l| rank_of(l)).collect();
    let mut next = vec![0usize; cap.len()];
    let mut holds: Vec<Option<usize>> = vec![None; p.app.len()];
    let mut count = vec![0u32; cap.len()];
    let mut free: VecDeque<usize> = (0..cap.len()).filter(|&v| cap[v] > 0).collect();
    let mut proposals = 0;
    while let Some(v) = free.pop_front() {
        while count[v] < cap[v] {
            let Some(&a) = p.vac[v].get(next[v]) else { break };
            next[v] += 1;
            proposals += 1;
            let Some(&r) = arank[a].get(&v) else { continue };
            match holds[a] {
                Some(cur) if arank[a][&cur] <= r => {}
                cur => {
                    holds[a] = Some(v);
                    count[v] += 1;
                    if let Some(c) = cur {
                        count[c] -= 1;
                        free.push_back(c);
                    }
                }
            }
        }
    }
    (holds, proposals)
}

fn blocking_pairs(p: &Prefs, cap: &[u32], m: &Matching) -> Vec<(usize, usize)> {
    let arank: Vec<_> = p.app.iter().map(|l| rank_of(l)).collect();
    let vrank: Vec<_> = p.vac.iter().map(|l| rank_of(l)).collect();
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); cap.len()];
    for (a, v) in m.iter().enumerate() {
        if let Some(v) = v {
            held[*v].push(a);
        }
    }
    let mut out = Vec::new();
    for (a, list) in p.app.iter().enumerate() {
        for &v in list {
            if m[a] == Some(v) {
                break; // everything after is worse for a
            }
            let Some(&ra) = vrank[v].get(&a) else { continue };
            let wants = (held[v].len() as u32) < cap[v] || held[v].iter().any(|x| vrank[v][x] > ra);
            if wants && arank[a].contains_key(&v) {
                out.push((a, v));
            }
        }
    }
    out
}

// ---------- report ----------
struct Summary {
    matched: usize,
    seats: u32,
    filled: u32,
    mean_app_rank: f64,
    mean_vac_rank: f64,
    proposals: usize,
    blocking: usize,
}
impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "matched {:>3} | seats filled {:>3}/{:<3} | applicant mean rank {:.2} | school mean rank {:.2} | proposals {:>4} | blocking pairs {}",
            self.matched, self.filled, self.seats, self.mean_app_rank, self.mean_vac_rank, self.proposals, self.blocking
        )
    }
}

fn summarize(p: &Prefs, cap: &[u32], m: &Matching, proposals: usize) -> Summary {
    let mut ar = Vec::new();
    let mut vr = Vec::new();
    for (a, v) in m.iter().enumerate() {
        if let Some(v) = *v {
            ar.push(p.app[a].iter().position(|&x| x == v).unwrap() as f64 + 1.0);
            vr.push(p.vac[v].iter().position(|&x| x == a).unwrap() as f64 + 1.0);
        }
    }
    let mean = |xs: &[f64]| if xs.is_empty() { 0.0 } else { xs.iter().sum::<f64>() / xs.len() as f64 };
    Summary {
        matched: ar.len(),
        seats: cap.iter().sum(),
        filled: ar.len() as u32,
        mean_app_rank: mean(&ar),
        mean_vac_rank: mean(&vr),
        proposals,
        blocking: blocking_pairs(p, cap, m).len(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str, d: u64| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(d);
    let n = get("--n", 50) as usize;
    let seed = get("--seed", 7);
    let trials = get("--trials", 1) as usize;
    let verbose = args.iter().any(|a| a == "--verbose");
    let dump = args.iter().any(|a| a == "--dump");
    let hts_bonus = args.iter().position(|a| a == "--hts-bonus").and_then(|i| args.get(i + 1)).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
    let real = args.iter().position(|a| a == "--schools").and_then(|i| args.get(i + 1)).map(|p| load_schools(p)).unwrap_or_default();

    let mut agg_same = 0usize;
    let mut agg_diff_people = 0usize;
    for t in 0..trials {
        let mut rng = Rng(seed + t as u64);
        let (apps, schools, vacs) = gen(n, &mut rng, &real);
        let p = build_prefs(&apps, &schools, &vacs, &mut rng, 20, hts_bonus);
        let cap: Vec<u32> = vacs.iter().map(|v| v.seats).collect();
        let (ma, pa) = da_applicants(&p, &cap);
        let (mv, pv) = da_vacancies(&p, &cap);
        let sa = summarize(&p, &cap, &ma, pa);
        let sv = summarize(&p, &cap, &mv, pv);
        let moved = ma.iter().zip(&mv).filter(|(x, y)| x != y).count();
        assert_eq!(sa.blocking, 0, "applicant-proposing matching must be stable");
        assert_eq!(sv.blocking, 0, "school-proposing matching must be stable");
        // rural hospitals: same set of matched applicants
        assert!(ma.iter().zip(&mv).all(|(x, y)| x.is_some() == y.is_some()), "rural hospitals theorem violated");
        if ma == mv {
            agg_same += 1;
        }
        if dump {
            for (vi, v) in vacs.iter().enumerate() {
                let fa = ma.iter().filter(|&&x| x == Some(vi)).count();
                let s = &schools[v.school];
                println!("{{\"t\":\"vac\",\"trial\":{t},\"seat\":\"{:?}\",\"boro\":\"{:?}\",\"hts\":{},\"seats\":{},\"filled\":{fa}}}", v.seat, s.boro, s.hard_to_staff, v.seats);
            }
            for (ai, a) in apps.iter().enumerate() {
                let r = |m: &Matching| m[ai].map(|v| p.app[ai].iter().position(|&x| x == v).unwrap() + 1).unwrap_or(0);
                println!("{{\"t\":\"app\",\"trial\":{t},\"status\":\"{:?}\",\"list\":{},\"rank_a\":{},\"rank_v\":{}}}", a.status, p.app[ai].len(), r(&ma), r(&mv));
            }
            continue;
        }
        agg_diff_people += moved;

        if trials == 1 {
            println!("gale-sim: {} applicants, {} schools, {} vacancies ({} seats), seed {}\n", apps.len(), schools.len(), vacs.len(), sa.seats, seed);
            let mut why: HashMap<&str, usize> = HashMap::new();
            for (ai, a) in apps.iter().enumerate() {
                if p.app[ai].is_empty() {
                    let r = vacs.iter().map(|v| eligible(a, v, &schools[v.school])).find_map(|r| r.err()).map(|e| match e {
                        Ineligible::NotCleared => "not cleared",
                        Ineligible::CertExpired => "cert expired",
                        Ineligible::NoCert | Ineligible::WrongBand => "no seat in their license area",
                    });
                    *why.entry(r.unwrap_or("no vacancies")).or_default() += 1;
                }
            }
            println!("applicants proposing: {sa}");
            println!("schools proposing:    {sv}");
            println!("differ between the two: {moved} applicants (both stable; same people matched)\n");
            println!("eligible for nothing: {:?}", why);
            let mut unfilled: Vec<String> = vacs.iter().enumerate().filter_map(|(vi, v)| {
                let got = ma.iter().filter(|&&x| x == Some(vi)).count() as u32;
                (got < v.seats).then(|| format!("{} {:?} ({}/{})", v.id, v.seat, got, v.seats))
            }).collect();
            unfilled.sort();
            println!("unfilled seats ({}):", unfilled.len());
            for u in &unfilled {
                println!("  {u}");
            }
            if verbose {
                println!("\nassignments (applicant-proposing):");
                for (ai, a) in apps.iter().enumerate() {
                    let what = match ma[ai] {
                        Some(v) => format!("{} (#{} of {})", vacs[v].id, p.app[ai].iter().position(|&x| x == v).unwrap() + 1, p.app[ai].len()),
                        None => format!("unmatched ({} on list)", p.app[ai].len()),
                    };
                    println!("  {} {:?} {:?} {:?} yrs {:>2}  -> {}", a.id, a.status, a.home, a.certs, a.years, what);
                }
            }
        }
    }
    if trials > 1 && !dump {
        println!("{trials} trials of {n}: all stable, rural hospitals held; identical matchings in {agg_same}, mean applicants differing {:.2}", agg_diff_people as f64 / trials as f64);
    }
}
