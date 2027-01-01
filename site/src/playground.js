// The "Try it" page: one prepared hiring pool (`pool.json`, written by
// `gale --plain pool` through site/scripts/playground.sh), shown on a map
// of the city and replayed round by round. Nothing is computed here except
// lookups over the exported JSON and replaying its rounds.

const SVG = "http://www.w3.org/2000/svg";
const miles = (km) => (km === null || km === undefined ? "–" : `${(km * 0.621371).toFixed(1)} mi`);
const TILES = [
  (q) => [q.matched, ` of ${pool.applicants.length}`, "teachers placed"],
  (q) => [q.first_choice, ` of ${q.matched}`, "got their first choice"],
  (q) => [miles(q.mean_distance_km), "", "average trip from home to school"],
  (q) => [q.blocking_pairs, "", "teachers who would rather be at a school that would rather have them"],
];
// Plain words for the terms of a score.
const TERMS = {
  distance_km: "commute", same_borough: "same borough", hts: "hard-to-staff school", need_index: "school need",
  enrolment: "school size", stated: "asked for", incumbent: "current school", cert_match: "license fit",
  excessed: "priority hire", experience_years: "experience", bilingual_ext: "bilingual",
};

const state = { selected: null, step: 0, timer: null };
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

// Lookups, and who is held where after each round.
const placement = new Map(pool.placements.map((p) => [p.applicant, p]));
const holders = new Map(pool.vacancies.map((v) => [v.id, []]));
for (const p of pool.placements) if (p.vacancy) holders.get(p.vacancy).push(p.applicant);
const heldAfter = [new Map()];
for (const round of pool.rounds) {
  const next = new Map(heldAfter.at(-1));
  for (const m of round.moves) m.vacancy ? next.set(m.applicant, m.vacancy) : next.delete(m.applicant);
  heldAfter.push(next);
}
const finished = () => state.step >= pool.rounds.length;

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

const layers = { land: s("g"), trips: s("g"), homes: s("g"), schools: s("g"), names: s("g") };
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
  const held = heldAfter[state.step];
  const selected = byId.get(state.selected);
  const moved = finished() ? new Set() : new Set((pool.rounds[state.step - 1]?.moves ?? []).map((m) => m.applicant));
  const on = (applicantId, vacancyId) =>
    selected && (isApplicant(selected) ? selected.id === applicantId : schoolOf(selected.id) === schoolOf(vacancyId));

  const trips = [], homes = [];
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
  layers.homes.replaceChildren(...homes);
  layers.schools.replaceChildren(...squares);
  $("map-figure").classList.toggle("dim", Boolean(selected));
}

// --- Playback --------------------------------------------------------------

function describeStep() {
  const total = pool.rounds.length;
  const placed = heldAfter[state.step].size;
  if (state.step === 0) return "Every teacher is about to ask for their first choice.";
  const r = pool.rounds[state.step - 1];
  return finished()
    ? `Done in ${total} rounds: ${placed} teachers placed, and none would rather be anywhere that would have them.`
    : `Round ${state.step} of ${total}. ${plural(r.asked, "teacher", "teachers")} asked, ${r.turned_away} turned away. ${placed} held so far; anyone turned away asks their next choice.`;
}

function stop() {
  clearInterval(state.timer);
  state.timer = null;
}
function go(step) {
  state.step = Math.max(0, Math.min(pool.rounds.length, step));
  if (finished()) stop();
  render();
}
function play() {
  if (state.timer) return stop(), render();
  if (finished()) state.step = 0;
  state.timer = setInterval(() => go(state.step + 1), 900);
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

function renderTiles() {
  $("results").replaceChildren(
    ...TILES.map((tile) => {
      const [value, of, what] = tile(pool.quality);
      return h("div", { className: "tile" },
        h("div", { className: "v" }, String(value), h("small", { textContent: of })),
        h("div", { className: "k", textContent: what }));
    }));
}

function renderTables() {
  $("applicants").tBodies[0].replaceChildren(
    ...pool.applicants.map((a) => {
      const p = placement.get(a.id);
      const where = p.vacancy ? link(p.vacancy) : h("span", { className: "muted", textContent: a.list.length ? "not placed" : "qualified for nothing open" });
      return h("tr", { className: a.id === state.selected ? "selected" : "" },
        h("td", {}, link(a.id)), h("td", {}, where),
        h("td", { className: "num", textContent: p.vacancy ? `${p.applicant_rank} of ${a.list.length}` : "" }));
    }));
  $("vacancies").tBodies[0].replaceChildren(
    ...pool.vacancies.map((v) => {
      const filledBy = holders.get(v.id);
      const by = h("td", {});
      filledBy.forEach((id, i) => by.append(i ? ", " : "", link(id)));
      if (!filledBy.length) by.append(h("span", { className: "muted", textContent: v.list.length ? "open" : "nobody qualified" }));
      return h("tr", { className: v.id === state.selected ? "selected" : "" },
        h("td", {}, link(v.id)),
        h("td", { className: "num", textContent: `${filledBy.length}/${v.seats}` }), by);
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
  const together = (other) => placement.get(applicant ? p.id : other).vacancy === (applicant ? other : p.id);
  const rows = p.list.map((choice, i) => {
    const name = h("td", {}, link(choice.id));
    name.append(h("div", { className: "small muted", textContent: terms(choice.score) }));
    return h("tr", {}, h("td", { className: "num", textContent: i + 1 }), name,
      h("td", {}, together(choice.id) ? mark("placed", "da") : null));
  });

  // Where the match put them.
  const result = h("dd", {});
  if (applicant) {
    const placed = placement.get(p.id);
    placed.vacancy
      ? result.append(link(placed.vacancy), ` (choice ${placed.applicant_rank} of ${p.list.length})`)
      : result.append(p.list.length ? "Not placed: every seat they qualify for went to someone the school ranked higher" : "Not qualified for any open seat");
  } else {
    const filledBy = holders.get(p.id);
    filledBy.forEach((id, i) => result.append(i ? ", " : "", link(id)));
    if (!filledBy.length) result.append(p.list.length ? "Left open: every qualified teacher was placed somewhere they prefer" : "Nobody in the pool is qualified");
  }

  const quote = applicant ? p.profile.statements[0]?.text : p.posting.description;
  const listTitle = applicant
    ? `Their preferences: ${plural(p.list.length, "seat", "seats")} they qualify for, favorite first`
    : `The school's preferences: ${plural(p.list.length, "qualified teacher", "qualified teachers")}, favorite first`;
  $("detail").replaceChildren(
    h("h3", { textContent: p.label, style: "margin-top:0" }),
    quote ? h("blockquote", { textContent: quote }) : null,
    facts(applicant ? teacherFacts(p, pool.pin.valid_ts.slice(0, 10)) : seatFacts(p)),
    h("dl", { className: "profile" }, h("dt", { textContent: applicant ? "Placed at" : "Filled by" }), result),
    h("h4", { textContent: listTitle }),
    p.list.length
      ? h("table", {}, h("tbody", {}, ...rows))
      : h("p", { className: "muted", textContent: applicant ? "No open seat matches this teacher's license, certificate and background check." : "No teacher in the pool is qualified for this seat." }),
    p.list.length ? h("p", { className: "small muted", textContent: "Under each name: what raised or lowered it on the list." }) : null);
  $("detail").scrollTop = 0;
}

function render() {
  $("step").textContent = describeStep();
  $("play").textContent = state.timer ? "Pause" : finished() ? "▶ Replay" : "▶ Play";
  $("back").disabled = state.step === 0;
  $("next").disabled = finished();
  renderMap();
  renderTables();
  renderDetail();
}

$("setup").textContent = `${pool.applicants.length} teachers and ${pool.seats} seats at ${schools.size} real NYC schools, on ${pool.pin.valid_ts.slice(0, 10)}.`;
$("play").addEventListener("click", play);
$("back").addEventListener("click", () => (stop(), go(state.step - 1)));
$("next").addEventListener("click", () => (stop(), go(state.step + 1)));
$("start").addEventListener("click", () => (stop(), go(0)));

// `?step=3&select=app:00004` links straight to a view.
const query = new URLSearchParams(location.search);
state.step = pool.rounds.length;
if (query.has("step")) state.step = Math.max(0, Math.min(state.step, Number(query.get("step")) || 0));
if (byId.has(query.get("select"))) state.selected = query.get("select");
renderTiles();
render();
