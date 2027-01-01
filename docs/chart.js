// Horizontal bar charts drawn by hand as inline SVG. No chart library.
//
//   barChart(el, {
//     rows: [{ label, values: [v0, v1?], tips: ["…", "…"] }],
//     series: [{ name, color }],   // a legend is drawn only for 2+ series
//     max: 1, format: (v) => "…",
//   })
//
// Redraw on resize: the chart is drawn at the container's width.

const NS = "http://www.w3.org/2000/svg";

function svg(tag, attrs, parent) {
  const el = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  if (parent) parent.appendChild(el);
  return el;
}

// A bar squared at the baseline, with a 4px rounded data end.
function barPath(x, y, w, h) {
  const r = Math.min(4, w, h / 2);
  return `M${x},${y}H${x + w - r}A${r},${r} 0 0 1 ${x + w},${y + r}V${y + h - r}A${r},${r} 0 0 1 ${x + w - r},${y + h}H${x}Z`;
}

export const pct = (v) => `${Math.round(v * 100)}%`;

export function barChart(el, { rows, series, max = 1, format = pct, labelWidth = 170 }) {
  // Drawn at the container's pixel width, so text stays at its CSS size.
  const width = Math.max(360, el.clientWidth || 560);
  el.replaceChildren();
  el.classList.add("chart");

  if (series.length >= 2) {
    const legend = document.createElement("div");
    legend.className = "legend";
    for (const s of series) {
      const item = document.createElement("span");
      item.style.setProperty("--c", s.color);
      item.textContent = s.name;
      legend.appendChild(item);
    }
    el.appendChild(legend);
  }

  const n = series.length;
  const barH = n === 1 ? 16 : 11;
  const gap = 2; // surface gap between a row's bars
  const rowH = n * barH + (n - 1) * gap + 10;
  const top = 18;
  const right = 44;
  const plotW = width - labelWidth - right;
  const height = top + rows.length * rowH + 4;
  const x = (v) => labelWidth + (Math.max(0, v) / max) * plotW;

  const root = svg("svg", { viewBox: `0 0 ${width} ${height}`, width, height, role: "img" });
  for (const t of [0, 0.25, 0.5, 0.75, 1]) {
    svg("line", { class: "grid", x1: x(t * max), x2: x(t * max), y1: top - 4, y2: height }, root);
    const label = svg("text", { class: "axis", x: x(t * max), y: 11, "text-anchor": "middle" }, root);
    label.textContent = format(t * max);
  }

  const tip = document.createElement("div");
  tip.className = "tooltip";

  rows.forEach((row, i) => {
    const y0 = top + i * rowH + 5;
    const g = svg("g", { class: "row" }, root);
    // Hit target: the whole row, wider than the marks.
    svg("rect", { class: "hit", x: 0, y: y0 - 5, width, height: rowH }, g);
    const name = svg("text", { x: labelWidth - 8, y: y0 + (rowH - 10) / 2 + 4, "text-anchor": "end" }, g);
    name.textContent = row.label;
    row.values.forEach((v, s) => {
      const y = y0 + s * (barH + gap);
      const w = Math.max(x(v) - labelWidth, 0);
      if (w > 0) svg("path", { d: barPath(labelWidth, y, w, barH), fill: series[s].color }, g);
      const value = svg("text", { x: labelWidth + w + 4, y: y + barH / 2 + 4 }, g);
      value.textContent = format(v);
    });
    g.addEventListener("mousemove", (e) => {
      tip.innerHTML = "";
      const head = document.createElement("strong");
      head.textContent = row.label;
      tip.appendChild(head);
      for (const line of row.tips) {
        tip.appendChild(document.createElement("br"));
        tip.appendChild(document.createTextNode(line));
      }
      const box = el.getBoundingClientRect();
      tip.style.display = "block";
      const left = Math.min(e.clientX - box.left + 12, box.width - tip.offsetWidth);
      tip.style.left = `${Math.max(0, left)}px`;
      tip.style.top = `${e.clientY - box.top + 14}px`;
    });
    g.addEventListener("mouseleave", () => (tip.style.display = "none"));
  });

  el.appendChild(root);
  el.appendChild(tip);
}
