// The 4×3 deferred-acceptance walkthrough. The rounds below are the ones
// gale-engine produces on this instance; crates/gale-engine/tests/site_walkthrough.rs
// checks the final matchings and round counts against the engine.

const T = ["Alice", "Bob", "Carol", "Dave"];
const S = ["P.S. 11", "P.S. 42", "P.S. 84"];
const CAP = [2, 1, 1];
const TPREF = [[1, 2, 0], [1, 0, 2], [2, 0, 1], [0, 2, 1]]; // teacher → schools, best first
const SPREF = [[1, 2, 0, 3], [2, 1, 0, 3], [3, 0, 1, 2]]; // school → teachers, best first

// One entry per round: proposals as [proposer, receiver], and rejections as
// [teacher, school] whichever side proposes.
const ROUNDS = {
  applicants: [
    {
      props: [[0, 1], [1, 1], [2, 2], [3, 0]],
      rejected: [[0, 1]],
      note: "Every teacher proposes to their first choice. P.S. 42 gets Alice and Bob, prefers Bob, holds him and rejects Alice. P.S. 84 holds Carol; P.S. 11 holds Dave.",
    },
    {
      props: [[0, 2]],
      rejected: [[2, 2]],
      note: "Alice proposes to her second choice, P.S. 84. It prefers Alice to Carol, so it holds Alice and rejects Carol. Nothing was final.",
    },
    {
      props: [[2, 0]],
      rejected: [],
      note: "Carol proposes to P.S. 11, which has a second seat and holds her next to Dave. Nobody is rejected, so the algorithm stops.",
    },
  ],
  employers: [
    {
      props: [[0, 1], [0, 2], [1, 2], [2, 3]],
      rejected: [[2, 1]],
      note: "Each school offers its seats to its top teachers: P.S. 11 to Bob and Carol, P.S. 42 to Carol, P.S. 84 to Dave. Carol prefers P.S. 11, so she holds it and rejects P.S. 42.",
    },
    {
      props: [[1, 1]],
      rejected: [[1, 0]],
      note: "P.S. 42 offers its seat to Bob, who prefers it to P.S. 11, so he holds P.S. 42 and rejects P.S. 11.",
    },
    {
      props: [[0, 0]],
      rejected: [],
      note: "P.S. 11 has a free seat again and offers it to Alice, its next choice. She has nothing better and holds it. Every school is full or out of candidates, so the algorithm stops.",
    },
  ],
};

// Pair as [teacher, school] whoever proposed.
const pair = (side, [from, to]) => (side === "applicants" ? [from, to] : [to, from]);

function states(side) {
  const held = new Set();
  const out = [{ held: new Set(), props: [], rejected: [], note: "Nobody has proposed yet. Press Next.", round: 0 }];
  ROUNDS[side].forEach((r, i) => {
    const props = r.props.map((p) => pair(side, p));
    for (const [t, s] of props) held.add(`${t},${s}`);
    for (const [t, s] of r.rejected) held.delete(`${t},${s}`);
    out.push({ held: new Set(held), props, rejected: r.rejected, note: r.note, round: i + 1 });
  });
  return out;
}

const svg = document.getElementById("walk-svg");
const log = document.getElementById("walk-log");
const stepLabel = document.getElementById("walk-step");
const NS = "http://www.w3.org/2000/svg";
const TX = 130, SX = 350, TY = (i) => 50 + i * 72, SY = (i) => 70 + i * 95;

function el(tag, attrs, text) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  if (text != null) e.textContent = text;
  svg.appendChild(e);
  return e;
}

let side = "applicants";
let seq = states(side);
let step = 0;
let playing = 0;

function draw() {
  const st = seq[step];
  [...svg.querySelectorAll(":not(title)")].forEach((n) => n.remove());
  const line = (t, s, attrs) => el("line", { x1: TX + 8, y1: TY(t), x2: SX - 8, y2: SY(s), "stroke-width": 2, ...attrs });
  for (const [t, s] of st.props) if (!st.held.has(`${t},${s}`)) line(t, s, { stroke: "var(--muted)", "stroke-dasharray": "5 4" });
  for (const [t, s] of st.rejected) line(t, s, { stroke: "var(--s2)", "stroke-dasharray": "3 4" });
  for (const key of st.held) {
    const [t, s] = key.split(",").map(Number);
    line(t, s, { stroke: "var(--s1)", "stroke-width": 3 });
  }
  T.forEach((name, i) => {
    el("circle", { class: "node", cx: TX, cy: TY(i), r: 7, "stroke-width": 1.5 });
    el("text", { x: TX - 14, y: TY(i) - 2, "text-anchor": "end", "font-weight": 600 }, name);
    el("text", { class: "pref", x: TX - 14, y: TY(i) + 13, "text-anchor": "end" }, TPREF[i].map((s) => S[s].replace("P.S. ", "")).join(" › "));
  });
  S.forEach((name, i) => {
    const n = [...st.held].filter((k) => k.endsWith(`,${i}`)).length;
    el("rect", { class: "node", x: SX - 7, y: SY(i) - 7, width: 14, height: 14, "stroke-width": 1.5 });
    el("text", { x: SX + 16, y: SY(i) - 2, "font-weight": 600 }, `${name}  ${n}/${CAP[i]}`);
    el("text", { class: "pref", x: SX + 16, y: SY(i) + 13 }, SPREF[i].map((t) => T[t]).join(" › "));
  });
  el("text", { class: "pref", x: TX, y: 22, "text-anchor": "middle" }, "teachers");
  el("text", { class: "pref", x: SX, y: 22, "text-anchor": "middle" }, "schools (seats)");

  const done = step === seq.length - 1;
  let html = `<p class="round">${st.round ? `Round ${st.round}` : "Start"}</p><p>${st.note}</p>`;
  if (done) {
    const by = T.map((name, t) => {
      const key = [...st.held].find((k) => k.startsWith(`${t},`));
      return `<li>${name} → ${key ? S[+key.split(",")[1]] : "unplaced"}</li>`;
    });
    html += `<p><strong>Stable matching</strong> (${side === "applicants" ? "teacher-optimal" : "school-optimal"}):</p><ul>${by.join("")}</ul>`;
  }
  log.innerHTML = html;
  stepLabel.textContent = `step ${step} of ${seq.length - 1}`;
  document.getElementById("walk-prev").disabled = step === 0;
  document.getElementById("walk-reset").disabled = step === 0;
  document.getElementById("walk-next").disabled = done;
}

function stop() {
  clearInterval(playing);
  playing = 0;
  document.getElementById("walk-play").textContent = "Play";
}

document.getElementById("walk-next").onclick = () => { stop(); step = Math.min(step + 1, seq.length - 1); draw(); };
document.getElementById("walk-prev").onclick = () => { stop(); step = Math.max(step - 1, 0); draw(); };
document.getElementById("walk-reset").onclick = () => { stop(); step = 0; draw(); };
document.getElementById("walk-play").onclick = () => {
  if (playing) return stop();
  if (step === seq.length - 1) step = 0;
  draw();
  document.getElementById("walk-play").textContent = "Pause";
  playing = setInterval(() => {
    if (step >= seq.length - 1) return stop();
    step++;
    draw();
  }, 1600);
};
for (const b of document.querySelectorAll("[data-proposer]")) {
  b.onclick = () => {
    stop();
    side = b.dataset.proposer;
    for (const o of document.querySelectorAll("[data-proposer]")) o.setAttribute("aria-pressed", String(o === b));
    seq = states(side);
    step = 0;
    draw();
  };
}
draw();
