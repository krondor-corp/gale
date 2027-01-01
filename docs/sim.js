// The simulator page: controls → gale-wasm's `simulate` → tiles, charts, tables.
import init, { simulate } from "./pkg/gale_wasm.js";
import { barChart, pct } from "./chart.js";

const S1 = "#257de0";
const S2 = "#f47230";
const MAX_ROWS = 300;

const form = document.getElementById("controls");
const statusLine = document.getElementById("status");
const $ = (id) => document.getElementById(id);
const fmtInt = (n) => n.toLocaleString("en-US");
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

let proposer = "applicants";
let lastParams = null;
let result = null;

// ---------- controls ----------

const OUTPUTS = {
  applicants: (v) => fmtInt(+v),
  seats_per_applicant: (v) => (+v).toFixed(2),
  swd_share: (v) => pct(+v),
  bilingual_share: (v) => pct(+v),
  tesol_share: (v) => pct(+v),
  stem_share: (v) => pct(+v),
  hts_incentive: (v) => (+v).toFixed(2),
};

function readParams() {
  const f = form.elements;
  for (const [name, fmt] of Object.entries(OUTPUTS)) f[`${name}_out`].value = fmt(f[name].value);
  return {
    applicants: +f.applicants.value,
    seats_per_applicant: +f.seats_per_applicant.value,
    swd_share: +f.swd_share.value,
    bilingual_share: +f.bilingual_share.value,
    tesol_share: +f.tesol_share.value,
    stem_share: +f.stem_share.value,
    hts_incentive: +f.hts_incentive.value,
    excessed_priority: f.excessed_priority.checked,
    proposer,
    seed: Math.max(0, Math.floor(+f.seed.value || 0)),
  };
}

const WORLD_KEYS = ["applicants", "seats_per_applicant", "swd_share", "bilingual_share", "tesol_share", "stem_share", "seed"];
const POLICY_KEYS = ["proposer", "hts_incentive", "excessed_priority"];

// A change to the proposer or a policy on the same world is diffed against
// the settings before it; a change to the world starts fresh.
function compareFor(params) {
  if (!lastParams) return null;
  if (WORLD_KEYS.some((k) => lastParams[k] !== params[k])) return null;
  if (POLICY_KEYS.every((k) => lastParams[k] === params[k])) return lastParams.compare ?? null;
  return { proposer: lastParams.proposer, hts_incentive: lastParams.hts_incentive, excessed_priority: lastParams.excessed_priority };
}

let timer = 0;
function schedule() {
  clearTimeout(timer);
  timer = setTimeout(run, 120);
}

form.addEventListener("input", schedule);
form.addEventListener("submit", (e) => e.preventDefault());
for (const b of form.querySelectorAll("[data-proposer]")) {
  b.addEventListener("click", () => {
    proposer = b.dataset.proposer;
    for (const o of form.querySelectorAll("[data-proposer]")) o.setAttribute("aria-pressed", String(o === b));
    schedule();
  });
}

// ---------- run ----------

function run() {
  const params = readParams();
  params.compare = compareFor(params);
  const t0 = performance.now();
  try {
    result = simulate(params);
  } catch (err) {
    statusLine.textContent = `Error: ${err}`;
    return;
  }
  const ms = performance.now() - t0;
  lastParams = params;
  const s = result.summary;
  statusLine.textContent = `${fmtInt(s.applicants)} applicants, ${fmtInt(s.schools)} schools, ${fmtInt(s.vacancies)} vacancies · seed ${params.seed} · matched in ${ms.toFixed(0)} ms by gale-engine (WebAssembly)`;
  renderTiles(s);
  renderDiff(result.policy_diff);
  renderCharts(result);
  renderProposer(s, result.proposer_moved);
  fillFilterOptions(result.assignments);
  renderAssignments();
}

// ---------- tiles ----------

function renderTiles(s) {
  const tiles = [
    [pct(s.fill_rate), `seats filled (${fmtInt(s.filled_seats)} of ${fmtInt(s.total_seats)})`],
    [pct(s.hts_fill_rate), "hard-to-staff seats filled"],
    [pct(s.other_fill_rate), "other seats filled"],
    [fmtInt(s.unmatched_applicants), "applicants unplaced"],
    [fmtInt(s.eligible_for_nothing), "eligible for nothing"],
    [s.mean_applicant_rank.toFixed(2), "mean choice placed (1 = first)"],
    [fmtInt(s.blocking_pairs), "blocking pairs (always 0)"],
    [fmtInt(s.proposer_diff_count), "differ between proposers"],
  ];
  $("tiles").innerHTML = tiles.map(([v, k]) => `<div class="tile"><div class="v">${esc(v)}</div><div class="k">${esc(k)}</div></div>`).join("");
}

// ---------- charts ----------

function renderCharts(r) {
  const diff = r.policy_diff;
  const series = diff ? [{ name: "Before", color: S2 }, { name: "Now", color: S1 }] : [{ name: "Now", color: S1 }];
  const fillRows = (rows) =>
    rows.map((row) => ({
      label: row.label,
      values: diff ? [row.compare_rate, row.rate] : [row.rate],
      tips: [
        `${pct(row.rate)} filled: ${fmtInt(row.filled)} of ${fmtInt(row.seats)} seats`,
        ...(diff ? [`before: ${pct(row.compare_rate)}`] : []),
      ],
    }));
  barChart($("chart-area"), { rows: fillRows(r.fill_by_area), series });
  barChart($("chart-borough"), { rows: fillRows(r.fill_by_borough), series });
  barChart($("chart-status"), {
    series,
    labelWidth: 170,
    rows: r.placed_by_status.map((row) => ({
      label: row.label,
      values: diff ? [row.compare_rate, row.rate] : [row.rate],
      tips: [
        `${pct(row.rate)} placed: ${fmtInt(row.placed)} of ${fmtInt(row.total)}`,
        `${fmtInt(row.ineligible)} eligible for nothing`,
        ...(diff ? [`before: ${pct(row.compare_rate)}`] : []),
      ],
    })),
  });
  $("status-note").textContent = r.placed_by_status
    .map((row) => `${row.label}: ${fmtInt(row.ineligible)} of ${fmtInt(row.total)} eligible for nothing`)
    .join(" · ");
}

// ---------- diffs ----------

const place = (p) => (p ? `${esc(p.school_dbn)} ${esc(p.license_area)} <span class="muted">(#${p.applicant_rank}${p.hard_to_staff ? ", HTS" : ""})</span>` : '<span class="muted">unplaced</span>');

function diffTable(entries) {
  const head = "<thead><tr><th>Applicant</th><th>Status</th><th>Change</th><th>Before</th><th>After</th></tr></thead>";
  const rows = entries
    .slice(0, MAX_ROWS)
    .map((e) => `<tr><td>${esc(e.applicant_id)}</td><td>${esc(e.status)}</td><td class="kind-${esc(e.kind)}">${esc(e.kind)}</td><td>${place(e.from)}</td><td>${place(e.to)}</td></tr>`)
    .join("");
  return head + `<tbody>${rows}</tbody>`;
}

function renderDiff(diff) {
  $("diff-section").hidden = !diff;
  if (!diff) return;
  $("diff-title").textContent = `Who moved: ${diff.label}`;
  const more = diff.entries.length > MAX_ROWS ? ` Showing the first ${MAX_ROWS}.` : "";
  $("diff-summary").textContent = `${fmtInt(diff.moved_count)} moved, ${fmtInt(diff.gained_count)} gained a seat, ${fmtInt(diff.lost_count)} lost one, ${fmtInt(diff.unchanged_count)} unchanged. Charts show before and now.${more} (#n = choice on the applicant's list; HTS = hard-to-staff.)`;
  $("diff-table").innerHTML = diffTable(diff.entries);
  $("diff-table").parentElement.hidden = diff.entries.length === 0;
}

function renderProposer(s, moved) {
  const el = $("proposer-note");
  if (!moved.length) {
    el.textContent = `Both sides proposing give the same matching for all ${fmtInt(s.applicants)} applicants. Both are stable, and with short, correlated lists there is little room between them.`;
    return;
  }
  el.innerHTML = `${fmtInt(moved.length)} of ${fmtInt(s.applicants)} applicants are placed differently when the other side proposes. Nobody gains or loses a seat (the rural hospitals theorem); they only swap. ` +
    `<details><summary>Show them</summary><div class="table-wrap" style="max-height:16rem"><table>${diffTable(moved.map((e) => ({ ...e, kind: "moved" })))}</table></div><p class="small muted">Before = applicants proposing, after = schools proposing.</p></details>`;
}

// ---------- assignments table ----------

const COLUMNS = [
  { key: "id", label: "Applicant", get: (a) => a.applicant_id },
  { key: "status", label: "Status", get: (a) => a.status },
  { key: "home", label: "Home", get: (a) => a.home_borough },
  { key: "certs", label: "Certificates", get: (a) => a.certs.join(", ") + (a.bilingual ? " + bilingual" : "") },
  { key: "years", label: "Yrs", get: (a) => a.years, num: true },
  { key: "list", label: "List", get: (a) => a.list_len, num: true, title: "Vacancies on the applicant's list" },
  { key: "school", label: "School", get: (a) => (a.placement ? `${a.placement.school_dbn} ${a.placement.school_name}` : "") },
  { key: "boro", label: "Borough", get: (a) => a.placement?.borough ?? "" },
  { key: "area", label: "License area", get: (a) => a.placement?.license_area ?? "" },
  { key: "rank", label: "Choice", get: (a) => a.placement?.applicant_rank ?? Infinity, num: true, show: (a) => a.placement?.applicant_rank ?? "–" },
  { key: "hts", label: "HTS", get: (a) => (a.placement?.hard_to_staff ? "yes" : ""), title: "Hard-to-staff school" },
];
let sort = { key: "id", dir: 1 };

function fillFilterOptions(rows) {
  const fill = (id, values) => {
    const sel = $(id);
    const keep = sel.value;
    const first = sel.options[0].outerHTML;
    sel.innerHTML = first + [...new Set(values)].sort().map((v) => `<option>${esc(v)}</option>`).join("");
    sel.value = keep;
  };
  fill("filter-status", rows.map((a) => a.status));
  fill("filter-borough", rows.filter((a) => a.placement).map((a) => a.placement.borough));
}

function reason(a) {
  if (!a.cleared) return "not cleared";
  if (!a.cert_valid) return "certificate expired";
  if (a.list_len === 0) return "no eligible vacancy";
  return "unplaced";
}

function renderAssignments() {
  if (!result) return;
  const text = $("filter-text").value.trim().toLowerCase();
  const status = $("filter-status").value;
  const borough = $("filter-borough").value;
  const matched = $("filter-matched").value;
  const rows = result.assignments.filter((a) => {
    if (status && a.status !== status) return false;
    if (borough && a.placement?.borough !== borough) return false;
    if (matched === "yes" && !a.placement) return false;
    if (matched === "no" && a.placement) return false;
    if (matched === "differs" && !a.other_side_differs) return false;
    if (text) {
      const hay = [a.applicant_id, a.status, a.home_borough, ...a.certs, a.placement?.school_dbn, a.placement?.school_name, a.placement?.license_area, a.placement?.vacancy_id].join(" ").toLowerCase();
      if (!hay.includes(text)) return false;
    }
    return true;
  });
  const col = COLUMNS.find((c) => c.key === sort.key);
  rows.sort((x, y) => {
    const a = col.get(x);
    const b = col.get(y);
    return (col.num ? a - b : String(a).localeCompare(String(b))) * sort.dir || x.applicant_id.localeCompare(y.applicant_id);
  });

  const head = COLUMNS.map((c) => {
    const aria = c.key === sort.key ? ` aria-sort="${sort.dir > 0 ? "ascending" : "descending"}"` : "";
    return `<th class="sortable${c.num ? " num" : ""}" data-key="${c.key}"${aria}${c.title ? ` title="${esc(c.title)}"` : ""}>${esc(c.label)}</th>`;
  }).join("");
  const body = rows
    .slice(0, MAX_ROWS)
    .map((a) => {
      const cells = COLUMNS.map((c) => {
        if (c.key === "school" && !a.placement) return `<td class="muted">${esc(reason(a))}</td>`;
        const v = c.show ? c.show(a) : c.get(a);
        return `<td${c.num ? ' class="num"' : ""}>${esc(v)}</td>`;
      });
      return `<tr>${cells.join("")}</tr>`;
    })
    .join("");
  $("assignments").innerHTML = `<thead><tr>${head}</tr></thead><tbody>${body}</tbody>`;
  const shown = Math.min(rows.length, MAX_ROWS);
  $("filter-count").textContent = `${fmtInt(rows.length)} of ${fmtInt(result.assignments.length)} match${rows.length > MAX_ROWS ? `; showing ${shown}` : ""}`;
}

$("assignments").addEventListener("click", (e) => {
  const th = e.target.closest("th[data-key]");
  if (!th) return;
  sort = th.dataset.key === sort.key ? { key: sort.key, dir: -sort.dir } : { key: th.dataset.key, dir: 1 };
  renderAssignments();
});
for (const id of ["filter-text", "filter-status", "filter-borough", "filter-matched"]) {
  $(id).addEventListener("input", renderAssignments);
}

let resizeTimer = 0;
window.addEventListener("resize", () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(() => result && renderCharts(result), 150);
});

// ---------- start ----------

init()
  .then(run)
  .catch((err) => {
    statusLine.textContent = `Could not load the engine: ${err}`;
  });
