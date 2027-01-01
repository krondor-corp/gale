// The playground: reads matchings prepared by `gale --plain compare`
// (site/scripts/playground.sh) and shows the two outcomes side by side.
// Nothing is computed here except lookups over the exported JSON.

const OUTCOMES = { deferred_acceptance: "Matched", random: "Random" };
const MEASURES = [
  ["matched", "Teachers placed", "Seats that got a qualified teacher."],
  ["first_choice", "Placed at their first choice", "Top of the teacher's own list."],
  ["mean_applicant_rank", "Mean rank on teachers' lists", "1 is everyone's first choice. Lower is better."],
  ["mean_vacancy_rank", "Mean rank on schools' lists", "1 is every school's first pick. Lower is better."],
  ["blocking_pairs", "Blocking pairs", "A teacher and a vacancy who would both rather have each other."],
  ["applicants_with_a_better_offer", "Teachers with a better offer", "In at least one blocking pair: likely to move."],
];

const state = { world: null, outcome: "deferred_acceptance", selected: null };
const $ = (id) => document.getElementById(id);

function h(tag, props = {}, ...children) {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...children.filter((c) => c !== null && c !== undefined));
  return el;
}

const fmt = (v) => (v === null || v === undefined ? "–" : Number.isInteger(v) ? String(v) : v.toFixed(2));
const mark = (text, kind) => h("span", { className: `mark ${kind}`, textContent: text });

// Index a loaded comparison by id, per outcome.
function prepare(c) {
  c.byId = new Map([...c.applicants, ...c.vacancies].map((p) => [p.id, p]));
  for (const key of Object.keys(OUTCOMES)) {
    const o = c[key];
    o.placement = new Map(o.placements.map((p) => [p.applicant, p]));
    o.holders = new Map(c.vacancies.map((v) => [v.id, []]));
    for (const p of o.placements) if (p.vacancy) o.holders.get(p.vacancy).push(p.applicant);
    o.blocking = new Set(o.blocking_pairs.map((b) => `${b.applicant}>${b.vacancy}`));
    o.movers = new Set(o.blocking_pairs.map((b) => b.applicant));
  }
  return c;
}

const label = (id) => state.world.byId.get(id).label;
const isApplicant = (p) => !("seats" in p);

function select(id) {
  state.selected = id;
  render();
}

function link(id) {
  return h("a", { href: "#", textContent: label(id), onclick: (e) => (e.preventDefault(), select(id)) });
}

function renderScoreboard() {
  const c = state.world;
  $("scoreboard").tBodies[0].replaceChildren(
    ...MEASURES.map(([key, name, meaning]) =>
      h("tr", {},
        h("td", { textContent: name }),
        h("td", { className: "num", textContent: fmt(c.deferred_acceptance.quality[key]) }),
        h("td", { className: "num", textContent: fmt(c.random.quality[key]) }),
        h("td", { className: "muted", textContent: meaning }))));
}

function renderBoard() {
  const c = state.world;
  const o = c[state.outcome];
  $("board-title").textContent = `Who went where: ${OUTCOMES[state.outcome].toLowerCase()}`;
  $("applicants").tBodies[0].replaceChildren(
    ...c.applicants.map((a) => {
      const p = o.placement.get(a.id);
      const where = p.vacancy ? link(p.vacancy) : h("span", { className: "muted", textContent: a.list.length ? "unplaced" : "qualified for nothing" });
      return h("tr", { className: a.id === state.selected ? "selected" : "" },
        h("td", {}, link(a.id)),
        h("td", {}, where),
        h("td", { className: "num", textContent: p.vacancy ? `${p.applicant_rank} of ${a.list.length}` : "" }),
        h("td", { className: "num", textContent: p.vacancy ? `${p.vacancy_rank} of ${c.byId.get(p.vacancy).list.length}` : "" }),
        h("td", {}, o.movers.has(a.id) ? mark("better offer", "better") : null));
    }));
  $("vacancies").tBodies[0].replaceChildren(
    ...c.vacancies.map((v) => {
      const holders = o.holders.get(v.id);
      const by = h("td", {});
      holders.forEach((id, i) => by.append(i ? ", " : "", link(id)));
      if (!holders.length) by.append(h("span", { className: "muted", textContent: v.list.length ? "open" : "nobody qualified" }));
      return h("tr", { className: v.id === state.selected ? "selected" : "" },
        h("td", {}, link(v.id)),
        h("td", { textContent: v.school }),
        h("td", { className: "num", textContent: `${holders.length}/${v.seats}` }),
        by);
    }));
}

// The score's terms, largest first: "stated +1.00 · hts −0.60".
function parts(score) {
  const terms = Object.entries(score.parts).sort((x, y) => Math.abs(y[1]) - Math.abs(x[1]));
  const text = terms.map(([k, v]) => `${k} ${v >= 0 ? "+" : "−"}${Math.abs(v).toFixed(2)}`).join(" · ");
  return (score.priority ? "priority · " : "") + text;
}

function renderDetail() {
  const c = state.world;
  const p = c.byId.get(state.selected);
  if (!p) {
    $("detail").replaceChildren(h("p", { className: "muted", textContent: "Click a teacher or a vacancy." }));
    return;
  }
  const applicant = isApplicant(p);
  // For each outcome: is `other` where this participant ended up?
  const together = (key, other) => {
    const [a, v] = applicant ? [p.id, other] : [other, p.id];
    return c[key].placement.get(a).vacancy === v;
  };
  const blocks = (other) => state.world[state.outcome].blocking.has(applicant ? `${p.id}>${other}` : `${other}>${p.id}`);
  const rows = p.list.map((choice, i) => {
    const other = c.byId.get(choice.id);
    const name = h("td", {}, link(choice.id));
    if (applicant) name.append(h("div", { className: "small muted", textContent: other.school }));
    name.append(h("div", { className: "small muted", textContent: parts(choice.score) }));
    const marks = h("td", {});
    if (together("deferred_acceptance", choice.id)) marks.append(mark("matched", "da"));
    if (together("random", choice.id)) marks.append(mark("random", "rnd"));
    if (blocks(choice.id)) marks.append(mark("would rather", "better"));
    return h("tr", {}, h("td", { className: "num", textContent: i + 1 }), name,
      h("td", { className: "num", textContent: choice.score.total.toFixed(2) }), marks);
  });
  const about = applicant
    ? `Qualified for ${p.list.length} ${p.list.length === 1 ? "vacancy" : "vacancies"}, best first by this teacher's own score.`
    : `${p.school} · ${p.license_area} · ${p.seats} ${p.seats === 1 ? "seat" : "seats"}. ${p.list.length} qualified, best first by the school's score.`;
  $("detail").replaceChildren(
    h("h3", { textContent: p.label, style: "margin-top:0" }),
    h("p", { className: "small muted", textContent: about }),
    p.list.length
      ? h("table", {}, h("thead", {}, h("tr", {},
          h("th", { className: "num", textContent: "#" }), h("th", { textContent: applicant ? "Vacancy" : "Teacher" }),
          h("th", { className: "num", textContent: "Score" }), h("th", {}))), h("tbody", {}, ...rows))
      : h("p", { className: "muted", textContent: applicant ? "No vacancy passes the hard eligibility rules for this teacher." : "No teacher passes the hard eligibility rules for this vacancy." }),
    h("p", { className: "small muted", textContent: `"would rather" marks blocking pairs under the ${OUTCOMES[state.outcome].toLowerCase()} outcome.` }));
}

function render() {
  for (const b of document.querySelectorAll("[data-outcome]")) b.setAttribute("aria-pressed", String(b.dataset.outcome === state.outcome));
  renderScoreboard();
  renderBoard();
  renderDetail();
}

async function load(world) {
  $("setup").textContent = "Loading…";
  const c = prepare(await (await fetch(`playground/${world.name}.json`)).json());
  state.world = c;
  state.selected = c.applicants.find((a) => c.random.movers.has(a.id))?.id ?? c.applicants[0]?.id ?? null;
  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const setup = world.setup.endsWith(".") ? world.setup : `${world.setup}.`;
  $("setup").textContent = `${setup} ${plural(c.applicants.length, "teacher", "teachers")}, ${plural(c.seats, "seat", "seats")} in ${plural(c.vacancies.length, "vacancy", "vacancies")}, read on ${c.pin.valid_ts.slice(0, 10)}.`;
  render();
}

const { worlds } = await (await fetch("playground/index.json")).json();
$("world").append(...worlds.map((w) => h("option", { value: w.name, textContent: w.title })));
$("world").addEventListener("change", () => load(worlds.find((w) => w.name === $("world").value)));
for (const b of document.querySelectorAll("[data-outcome]")) b.addEventListener("click", () => ((state.outcome = b.dataset.outcome), render()));
// `?world=capacity-two&outcome=random` links straight to a view.
const query = new URLSearchParams(location.search);
if (query.get("outcome") in OUTCOMES) state.outcome = query.get("outcome");
const start = worlds.find((w) => w.name === (query.get("world") ?? "world-50")) ?? worlds[0];
$("world").value = start.name;
load(start);
