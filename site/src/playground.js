// The "Try it" page: one prepared hiring pool (`pool.json`, written by
// `gale --plain compare` through site/scripts/playground.sh), shown on a map
// of the city and replayed step by step. Nothing is computed here except
// lookups over the exported JSON and replaying its rounds.

const OUTCOMES = { deferred_acceptance: "Matched", random: "Random" };
const SVG = "http://www.w3.org/2000/svg";
const miles = (km) => (km === null || km === undefined ? "–" : `${(km * 0.621371).toFixed(1)} mi`);
const MEASURES = [
  ["Teachers placed", (q) => q.matched, "About the same either way."],
  ["Got their first choice", (q) => q.first_choice, "The seat at the top of the teacher's own list."],
  ["Average trip to school", (q) => miles(q.mean_distance_km), "Straight line from home."],
  ["Have a better offer elsewhere", (q) => q.applicants_with_a_better_offer, "Would rather be at another school that would rather have them. Likely to leave."],
];
// Plain words for the terms of a score.
const TERMS = {
  distance_km: "commute", same_borough: "same borough", hts: "hard-to-staff school", need_index: "school need",
  enrolment: "school size", stated: "asked for", incumbent: "current school", cert_match: "license fit",
  excessed: "priority hire", experience_years: "experience", bilingual_ext: "bilingual",
};

const state = { outcome: "deferred_acceptance", selected: null, step: 0, timer: null };
const $ = (id) => document.getElementById(id);

function h(tag, props = {}, ...children) {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...children.filter((c) => c !== null && c !== undefined));
  return el;
}
function s(tag, attrs = {}, ...children) {
  const el = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  el.append(...children);
  return el;
}
const mark = (text, kind) => h("span", { className: `mark ${kind}`, textContent: text });
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

// Prepared data: embedded in the page by site/scripts/build.mjs, or fetched
// when the sources are served as they are.
async function data(name) {
  const embedded = document.getElementById(`data-${name}`);
  return embedded ? JSON.parse(embedded.textContent) : (await fetch(`${name}.json`)).json();
}
const [pool, city] = [await data("pool"), await data("nyc-boroughs")];
const byId = new Map([...pool.applicants, ...pool.vacancies].map((p) => [p.id, p]));
const isApplicant = (p) => !("seats" in p);

// Plain names: "Teacher 12", "Special ed 7–12 at P.S. 11".
const AREAS = { swd: "Special ed", esol: "ESOL", ela: "English", math: "Math", childhood: "Childhood", early: "Early childhood" };
function subject(area) {
  const words = area.split("_");
  const grades = words.filter((w) => /^\d+$/.test(w));
  const names = words.filter((w) => !/^\d+$/.test(w)).map((w, i) => AREAS[w] ?? (i ? w : w[0].toUpperCase() + w.slice(1)));
  return names.join(" ") + (grades.length === 2 ? ` ${grades[0]}–${grades[1]}` : "");
}
for (const a of pool.applicants) a.label = a.label.replace(/^Applicant 0*/, "Teacher ");
for (const v of pool.vacancies) v.label = `${subject(v.license_area)} at ${v.school}`;
const label = (id) => byId.get(id).label;

// Per outcome: lookups, and who is held where after each step.
for (const key of Object.keys(OUTCOMES)) {
  const o = pool[key];
  o.placement = new Map(o.placements.map((p) => [p.applicant, p]));
  o.holders = new Map(pool.vacancies.map((v) => [v.id, []]));
  for (const p of o.placements) if (p.vacancy) o.holders.get(p.vacancy).push(p.applicant);
  o.blocking = new Set(o.blocking_pairs.map((b) => `${b.applicant}>${b.vacancy}`));
  o.movers = new Set(o.blocking_pairs.map((b) => b.applicant));
  o.held = [new Map()];
  for (const round of o.rounds) {
    const next = new Map(o.held.at(-1));
    for (const m of round.moves) m.vacancy ? next.set(m.applicant, m.vacancy) : next.delete(m.applicant);
    o.held.push(next);
  }
}
const outcome = () => pool[state.outcome];
const finished = () => state.step >= outcome().rounds.length;

// --- The map ---------------------------------------------------------------

const W = 640, H = 560, PAD = 14;
const points = city.boroughs.flatMap((b) => b.rings.flat());
const lon0 = Math.min(...points.map((p) => p[0])), lon1 = Math.max(...points.map((p) => p[0]));
const lat0 = Math.min(...points.map((p) => p[1])), lat1 = Math.max(...points.map((p) => p[1]));
const squash = Math.cos(((lat0 + lat1) / 2) * (Math.PI / 180));
const scale = Math.min((W - 2 * PAD) / ((lon1 - lon0) * squash), (H - 2 * PAD) / (lat1 - lat0));
const offX = (W - (lon1 - lon0) * squash * scale) / 2;
const xy = ({ lat, lon }) => [offX + (lon - lon0) * squash * scale, PAD + (lat1 - lat) * scale];
const fix = (n) => n.toFixed(1);

const layers = { land: s("g"), trips: s("g"), rather: s("g"), homes: s("g"), schools: s("g"), names: s("g") };
$("map").append(...Object.values(layers));
for (const b of city.boroughs) {
  const d = b.rings.map((r) => "M" + r.map(([lon, lat]) => xy({ lat, lon }).map(fix).join(",")).join("L") + "Z").join("");
  const main = b.rings.reduce((x, y) => (y.length > x.length ? y : x));
  const [cx, cy] = xy({ lon: main.reduce((t, p) => t + p[0], 0) / main.length, lat: main.reduce((t, p) => t + p[1], 0) / main.length });
  layers.land.append(s("path", { class: "boro", d }));
  layers.names.append(s("text", { class: "boro-name", x: fix(cx), y: fix(cy) }, b.name));
}

// One marker per school building; its vacancies share it.
const schools = new Map();
for (const v of pool.vacancies) {
  if (!v.location) continue;
  const key = `${v.location.lat},${v.location.lon}`;
  if (!schools.has(key)) schools.set(key, { name: v.school, at: xy(v.location), vacancies: [] });
  schools.get(key).vacancies.push(v.id);
}
const schoolOf = (vacancyId) => { const v = byId.get(vacancyId); return v.location && schools.get(`${v.location.lat},${v.location.lon}`); };

function renderMap() {
  const o = outcome();
  const held = o.held[state.step];
  const selected = byId.get(state.selected);
  const moved = finished() ? new Set() : new Set((o.rounds[state.step - 1]?.moves ?? []).map((m) => m.applicant));
  const on = (applicantId, vacancyId) =>
    selected && (isApplicant(selected) ? selected.id === applicantId : schoolOf(selected.id) === schoolOf(vacancyId));

  const trips = [], homes = [], rather = [];
  for (const a of pool.applicants) {
    if (!a.home) continue;
    const [x, y] = xy(a.home);
    const vacancy = held.get(a.id);
    const school = vacancy && schoolOf(vacancy);
    if (school) {
      const cls = `trip${on(a.id, vacancy) ? " on" : ""}${moved.has(a.id) ? " new" : ""}`;
      trips.push(s("line", { class: cls, x1: fix(x), y1: fix(y), x2: fix(school.at[0]), y2: fix(school.at[1]) }));
    }
    const cls = `home${vacancy ? "" : " unplaced"}${a.id === state.selected ? " on" : ""}${moved.has(a.id) && !vacancy ? " out" : ""}`;
    const dot = s("circle", { class: cls, cx: fix(x), cy: fix(y), r: a.id === state.selected ? 5 : 3.5 },
      s("title", {}, `${a.label}${vacancy ? `: ${byId.get(vacancy).school}` : ": not placed"}`));
    dot.addEventListener("click", () => select(a.id));
    homes.push(dot);
    // Where the selected teacher would rather be, once the result is final.
    if (finished() && a.id === state.selected) {
      for (const choice of a.list) {
        const alt = o.blocking.has(`${a.id}>${choice.id}`) && schoolOf(choice.id);
        if (alt) rather.push(s("line", { class: "rather", x1: fix(x), y1: fix(y), x2: fix(alt.at[0]), y2: fix(alt.at[1]) }));
      }
    }
  }
  const squares = [...schools.values()].map((school) => {
    const seats = school.vacancies.reduce((t, id) => t + byId.get(id).seats, 0);
    const filled = [...held.values()].filter((id) => schoolOf(id) === school).length;
    const lit = selected && !isApplicant(selected) && schoolOf(selected.id) === school;
    const sq = s("rect", { class: `school${lit ? " on" : ""}`, x: fix(school.at[0] - 5), y: fix(school.at[1] - 5), width: 10, height: 10 },
      s("title", {}, `${school.name}: ${filled} of ${plural(seats, "seat", "seats")} filled`));
    sq.addEventListener("click", () => select(school.vacancies[0]));
    return sq;
  });
  layers.trips.replaceChildren(...trips);
  layers.rather.replaceChildren(...rather);
  layers.homes.replaceChildren(...homes);
  layers.schools.replaceChildren(...squares);
  $("map-figure").classList.toggle("dim", Boolean(selected));
}

// --- Playback --------------------------------------------------------------

function describeStep() {
  const o = outcome();
  const total = o.rounds.length;
  const placed = o.held[state.step].size;
  if (state.step === 0) return state.outcome === "random" ? "Teachers take turns in a random order." : "Every teacher is about to ask for their first choice.";
  const r = o.rounds[state.step - 1];
  if (state.outcome === "random") {
    const who = r.moves[0];
    const last = who ? `${label(who.applicant)} took a seat at ${byId.get(who.vacancy).school}.` : "The next teacher found every seat they qualify for taken.";
    return finished() ? `Done in ${total} turns: ${placed} teachers placed, with no say in where.` : `Turn ${state.step} of ${total}. ${last} ${placed} placed so far.`;
  }
  const line = `${plural(r.asked, "teacher", "teachers")} asked, ${r.turned_away} turned away.`;
  return finished()
    ? `Done in ${total} rounds: ${placed} teachers placed, and none would rather be anywhere that would have them.`
    : `Round ${state.step} of ${total}. ${line} ${placed} held so far; anyone turned away asks their next choice.`;
}

function stop() {
  clearInterval(state.timer);
  state.timer = null;
}
function go(step) {
  state.step = Math.max(0, Math.min(outcome().rounds.length, step));
  if (finished()) stop();
  render();
}
function play() {
  if (state.timer) return stop(), render();
  if (finished()) state.step = 0;
  state.timer = setInterval(() => go(state.step + 1), state.outcome === "random" ? 70 : 900);
  go(state.step + 1);
}

// --- Tables and the detail panel --------------------------------------------

function select(id) {
  state.selected = state.selected === id ? null : id;
  render();
}
function link(id) {
  return h("a", { href: "#", textContent: label(id), onclick: (e) => (e.preventDefault(), select(id)) });
}

function renderScoreboard() {
  const [m, r] = [pool.deferred_acceptance.quality, pool.random.quality];
  $("scoreboard").tBodies[0].replaceChildren(
    ...MEASURES.map(([name, value, meaning]) =>
      h("tr", {}, h("td", { textContent: name }), h("td", { className: "num", textContent: value(m) }),
        h("td", { className: "num", textContent: value(r) }), h("td", { className: "muted", textContent: meaning }))));
}

function renderTables() {
  const o = outcome();
  $("applicants").tBodies[0].replaceChildren(
    ...pool.applicants.map((a) => {
      const p = o.placement.get(a.id);
      const where = p.vacancy ? link(p.vacancy) : h("span", { className: "muted", textContent: a.list.length ? "not placed" : "qualified for nothing open" });
      return h("tr", { className: a.id === state.selected ? "selected" : "" },
        h("td", {}, link(a.id)), h("td", {}, where),
        h("td", { className: "num", textContent: p.vacancy ? `${p.applicant_rank} of ${a.list.length}` : "" }),
        h("td", {}, o.movers.has(a.id) ? mark("better offer", "better") : null));
    }));
  $("vacancies").tBodies[0].replaceChildren(
    ...pool.vacancies.map((v) => {
      const holders = o.holders.get(v.id);
      const by = h("td", {});
      holders.forEach((id, i) => by.append(i ? ", " : "", link(id)));
      if (!holders.length) by.append(h("span", { className: "muted", textContent: v.list.length ? "open" : "nobody qualified" }));
      return h("tr", { className: v.id === state.selected ? "selected" : "" },
        h("td", {}, link(v.id)),
        h("td", { className: "num", textContent: `${holders.length}/${v.seats}` }), by);
    }));
}

// A score's terms in plain words, largest first: "asked for +1.00 · commute −0.68".
function terms(score) {
  const list = Object.entries(score.parts).sort((x, y) => Math.abs(y[1]) - Math.abs(x[1]));
  const text = list.map(([k, v]) => `${TERMS[k] ?? k.replaceAll("_", " ")} ${v >= 0 ? "+" : "−"}${Math.abs(v).toFixed(2)}`).join(" · ");
  return (score.priority ? "priority hire · " : "") + text;
}

// --- Profiles, in plain words -------------------------------------------------

const BOROUGHS = { M: "Manhattan", X: "the Bronx", K: "Brooklyn", Q: "Queens", R: "Staten Island" };
const BANDS = { elementary: "elementary schools", middle: "middle schools", high: "high schools", k8: "K–8 schools", k12: "K–12 schools", "6-12": "6–12 schools" };
const SETTINGS = { general_ed: "General education class", ict: "Co-taught class (ICT)", self_contained: "Self-contained special ed class" };
const schoolNames = new Map(pool.vacancies.map((v) => [v.school_profile.dbn, v.school]));
const words = (value) => String(value).replaceAll("_", " ");
const cap = (text) => text[0].toUpperCase() + text.slice(1);

function status(st) {
  const at = (dbn) => (dbn ? ` at ${schoolNames.get(dbn) ?? dbn}` : "");
  if (st.kind === "new_hire") return "New hire";
  if (st.kind === "current_doe") return `Teaching now${at(st.current_school)}, ${st.principal_release ? "free to transfer" : "not yet released to transfer"}`;
  if (st.kind === "excessed_atr") return `Lost their position${at(st.former_school)} to budget cuts; schools must consider them first`;
  return "Returning to teaching";
}
function wish({ trait_spec: t }) {
  if (t.kind === "grade_band") return BANDS[t.band] ?? `${t.band} schools`;
  if (t.kind === "borough") return `a school in ${BOROUGHS[t.borough] ?? t.borough}`;
  if (t.kind === "district") return `district ${t.district}`;
  if (t.kind === "max_commute_minutes") return `a commute under ${t.minutes} minutes`;
  if (t.kind === "hard_to_staff") return "a hard-to-staff school";
  return words(Object.values(t).slice(1).join(" ") || t.kind);
}
function teacherFacts(a, today) {
  const p = a.profile;
  const certs = p.certificates.map((c) => `${c.title}${c.expires_on && c.expires_on < today ? " (expired)" : ""}`);
  const langs = p.languages.filter((l) => l !== "english");
  return [
    ["Status", status(p.status)],
    ["Experience", p.years_experience ? plural(p.years_experience, "year", "years") + (p.tenured ? ", tenured" : "") : "None yet"],
    ["Certified in", certs.join("; ") || "Nothing on file"],
    p.extensions.length ? ["Also", p.extensions.map((e) => `${words(e.kind ?? "extension")}${e.language ? ` (${cap(e.language)})` : ""}`).join("; ")] : null,
    langs.length ? ["Also speaks", langs.map(cap).join(", ")] : null,
    ["Background check", { cleared: "Cleared", pending: "Still pending", not_started: "Not started" }[p.clearance] ?? cap(words(p.clearance))],
    ["Looking for", p.preferences.map(wish).join(", ") || "No stated preference"],
  ].filter(Boolean);
}
function seatFacts(v) {
  const sp = v.school_profile;
  const post = v.posting;
  return [
    ["School", `${v.school}, ${BOROUGHS[sp.borough] ?? sp.borough}`],
    ["Kind", `${cap(words(sp.band))} school${sp.hard_to_staff ? ", hard to staff" : ""}`],
    v.enrolment ? ["Students", v.enrolment.toLocaleString("en-US")] : null,
    v.need_index !== undefined ? ["Students in economic need", `${Math.round(v.need_index * 100)}%`] : null,
    ["Teaching", `${subject(post.subject)}, grades ${post.grade_band.replace("-", "–")}`],
    ["Class", SETTINGS[post.setting] ?? cap(words(post.setting))],
    ["Seats", String(post.seats)],
    ["Ranks teachers by", "Hiring priority, then experience and license fit"],
  ].filter(Boolean);
}
const facts = (rows) => h("dl", { className: "profile" }, ...rows.flatMap(([k, v]) => [h("dt", { textContent: k }), h("dd", { textContent: v })]));

function renderDetail() {
  const p = byId.get(state.selected);
  if (!p) {
    $("detail").replaceChildren(h("p", { className: "muted", textContent: "Click a teacher or a school, on the map or in the lists, to see their profile, who they ranked, and where each result put them." }));
    return;
  }
  const applicant = isApplicant(p);
  const together = (key, other) => pool[key].placement.get(applicant ? p.id : other).vacancy === (applicant ? other : p.id);
  const blocks = (other) => outcome().blocking.has(applicant ? `${p.id}>${other}` : `${other}>${p.id}`);
  const rows = p.list.map((choice, i) => {
    const name = h("td", {}, link(choice.id));
    name.append(h("div", { className: "small muted", textContent: terms(choice.score) }));
    const marks = h("td", {});
    if (together("deferred_acceptance", choice.id)) marks.append(mark("matched", "da"));
    if (together("random", choice.id)) marks.append(mark("random", "rnd"));
    if (blocks(choice.id)) marks.append(mark("would rather", "better"));
    return h("tr", {}, h("td", { className: "num", textContent: i + 1 }), name, marks);
  });

  // Where each result put them.
  const results = Object.entries(OUTCOMES).map(([key, name]) => {
    const dd = h("dd", {});
    if (applicant) {
      const placed = pool[key].placement.get(p.id);
      placed.vacancy
        ? dd.append(link(placed.vacancy), ` (choice ${placed.applicant_rank} of ${p.list.length})`)
        : dd.append(p.list.length ? "Not placed" : "Not qualified for any open seat");
    } else {
      const holders = pool[key].holders.get(p.id);
      holders.forEach((id, i) => dd.append(i ? ", " : "", link(id)));
      if (!holders.length) dd.append(p.list.length ? "Left open" : "Nobody qualified");
    }
    return [h("dt", { textContent: name }), dd];
  });

  const quote = applicant ? p.profile.statements[0]?.text : p.posting.description;
  const listTitle = applicant
    ? `Their preferences: ${plural(p.list.length, "seat", "seats")} they qualify for, favorite first`
    : `The school's preferences: ${plural(p.list.length, "qualified teacher", "qualified teachers")}, favorite first`;
  $("detail").replaceChildren(
    h("h3", { textContent: p.label, style: "margin-top:0" }),
    quote ? h("blockquote", { textContent: quote }) : null,
    facts(applicant ? teacherFacts(p, pool.pin.valid_ts.slice(0, 10)) : seatFacts(p)),
    h("h4", { textContent: applicant ? "Where they ended up" : "Who filled it" }),
    h("dl", { className: "profile" }, ...results.flat()),
    h("h4", { textContent: listTitle }),
    p.list.length
      ? h("table", {}, h("tbody", {}, ...rows))
      : h("p", { className: "muted", textContent: applicant ? "No open seat matches this teacher's license, certificate and background check." : "No teacher in the pool is qualified for this seat." }),
    p.list.length ? h("p", { className: "small muted", textContent: "Under each name: what raised or lowered it on the list." }) : null);
  $("detail").scrollTop = 0;
}

function render() {
  for (const b of document.querySelectorAll("[data-outcome]")) b.setAttribute("aria-pressed", String(b.dataset.outcome === state.outcome));
  $("board-title").textContent = `Who went where: ${OUTCOMES[state.outcome].toLowerCase()}`;
  $("step").textContent = describeStep();
  $("play").textContent = state.timer ? "Pause" : finished() ? "▶ Replay" : "▶ Play";
  $("back").disabled = state.step === 0;
  $("next").disabled = finished();
  renderMap();
  renderTables();
  renderDetail();
}

$("setup").textContent = `${pool.applicants.length} teachers and ${pool.seats} seats at ${schools.size} real NYC schools, on ${pool.pin.valid_ts.slice(0, 10)}.`;
for (const b of document.querySelectorAll("[data-outcome]")) {
  b.addEventListener("click", () => {
    stop();
    state.outcome = b.dataset.outcome;
    state.step = outcome().rounds.length;
    render();
  });
}
$("play").addEventListener("click", play);
$("back").addEventListener("click", () => (stop(), go(state.step - 1)));
$("next").addEventListener("click", () => (stop(), go(state.step + 1)));
$("start").addEventListener("click", () => (stop(), go(0)));

// `?outcome=random&step=3` links straight to a view.
const query = new URLSearchParams(location.search);
if (query.get("outcome") in OUTCOMES) state.outcome = query.get("outcome");
state.step = outcome().rounds.length;
if (query.has("step")) state.step = Math.max(0, Math.min(state.step, Number(query.get("step")) || 0));
if (byId.has(query.get("select"))) state.selected = query.get("select");
renderScoreboard();
render();
