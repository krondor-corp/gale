"""Preliminary gale simulation charts: dependency-free SVG from gale-sim --dump output.
usage: python3 make.py <outdir>"""
import json, sys, collections, html

OUT = sys.argv[1]
BLUE, ORANGE = "#257de0", "#f47230"
INK, INK2, GRID, SURF = "#191919", "#666666", "#e6e6e6", "#ffffff"
NOTE = "Simulated: synthetic applicants, real NYC school list (2019–21), prototype rules"
FONT = 'font-family="Inter, system-ui, sans-serif"'


def load(p):
    return [json.loads(l) for l in open(p)]


def svg(w, h, body, title, sub):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" {FONT}>'
            f'<rect width="{w}" height="{h}" fill="{SURF}"/>'
            f'<text x="24" y="30" font-size="16" font-weight="600" fill="{INK}">{html.escape(title)}</text>'
            f'<text x="24" y="50" font-size="12" fill="{INK2}">{html.escape(sub)}</text>'
            f'{body}<text x="24" y="{h-12}" font-size="11" fill="{INK2}">{NOTE}</text></svg>')


def hbars(rows, title, sub, fname, fmt=lambda v: f"{v:.0%}", vmax=1.0):
    """rows: [(label, value, tooltip)] single series horizontal bars."""
    w, left, right, top, bh, gap = 720, 190, 70, 84, 20, 8
    h = top + len(rows) * (bh + gap) + 40
    pw = w - left - right
    b = []
    for t in [0, .25, .5, .75, 1.0]:
        x = left + pw * t / vmax * vmax
        b.append(f'<line x1="{x}" y1="{top-6}" x2="{x}" y2="{h-40}" stroke="{GRID}"/>'
                 f'<text x="{x}" y="{top-10}" font-size="11" fill="{INK2}" text-anchor="middle">{fmt(t*vmax)}</text>')
    for i, (lab, v, tip) in enumerate(rows):
        y = top + i * (bh + gap)
        bw = max(pw * v / vmax, 2)
        b.append(f'<text x="{left-8}" y="{y+bh*0.7}" font-size="12" fill="{INK}" text-anchor="end">{html.escape(lab)}</text>'
                 f'<g><title>{html.escape(tip)}</title><rect x="{left}" y="{y}" width="{bw}" height="{bh}" rx="4" fill="{BLUE}"/>'
                 f'<rect x="{left}" y="{y}" width="{min(4,bw)}" height="{bh}" fill="{BLUE}"/></g>'
                 f'<text x="{left+bw+6}" y="{y+bh*0.7}" font-size="12" fill="{INK}">{fmt(v)}</text>')
    open(f"{OUT}/{fname}", "w").write(svg(w, h, "".join(b), title, sub))


SEAT = {"Plain(Childhood1to6)": "Childhood 1–6", "Plain(Swd1to6)": "SWD 1–6", "Plain(Swd7to12)": "SWD 7–12",
        "Plain(Tesol)": "TESOL", "Plain(PhysEd)": "Physical Ed", "Plain(Bio7to12)": "Biology 7–12",
        "Plain(Math7to12)": "Math 7–12", "IctMath": "ICT Math (Math or SWD)", "Plain(Ela7to12)": "ELA 7–12",
        "Bilingual(Childhood1to6)": "Bilingual Childhood", "Bilingual(SocStudies7to12)": "Bilingual Soc. St."}

base = load("base.jsonl")
vac = [r for r in base if r["t"] == "vac"]
app = [r for r in base if r["t"] == "app"]
trials = len({r["trial"] for r in base})

# 1. fill rate by seat type
agg = collections.defaultdict(lambda: [0, 0])
for r in vac:
    agg[r["seat"]][0] += r["filled"]; agg[r["seat"]][1] += r["seats"]
rows = sorted(((SEAT[k], f / s, f"{SEAT[k]}: {f/s:.1%} of {s/trials:.1f} seats/trial filled") for k, (f, s) in agg.items()), key=lambda x: x[1])
hbars(rows, "Shortage areas go unfilled", f"Share of seats filled, by license area · 500 applicants, {trials} trials", "fill-by-area.svg")

# 2. fill rate by borough
agg = collections.defaultdict(lambda: [0, 0])
for r in vac:
    agg[r["boro"]][0] += r["filled"]; agg[r["boro"]][1] += r["seats"]
rows = sorted(((k.replace("StatenIsland", "Staten Island"), f / s, f"{k}: {f/s:.1%}") for k, (f, s) in agg.items()), key=lambda x: x[1])
hbars(rows, "Fill rate by borough", f"Share of seats filled · 500 applicants, {trials} trials", "fill-by-borough.svg")

# 3. outcome by applicant status
agg = collections.defaultdict(lambda: [0, 0, 0])
for r in app:
    a = agg[r["status"]]; a[1] += 1; a[0] += r["rank_a"] > 0; a[2] += r["list"] == 0
lab = {"NewHire": "New hire", "Transfer": "Open Market transfer", "Excessed": "Excessed (ATR)"}
rows = [(lab[k], m / n, f"{lab[k]}: {m/n:.1%} placed; {e/n:.1%} eligible for nothing") for k, (m, n, e) in agg.items()]
hbars(sorted(rows, key=lambda x: x[1]), "Who gets placed", "Share of applicants matched, by status (excessed get school-side priority)", "placed-by-status.svg")

# 4. policy sweep: hard-to-staff bonus -> fill rate, two series
sw = load("sweep.jsonl")
agg = collections.defaultdict(lambda: [0, 0])
for r in sw:
    agg[(r["bonus"], r["hts"])][0] += r["filled"]; agg[(r["bonus"], r["hts"])][1] += r["seats"]
xs = sorted({k[0] for k in agg})
w, h, left, right, top, bot = 720, 400, 60, 150, 70, 80
pw, ph = w - left - right, h - top - bot
ys = [v[0] / v[1] for v in agg.values()]
lo, hi = 0.5, 1.0
X = lambda x: left + pw * (x - xs[0]) / (xs[-1] - xs[0])
Y = lambda y: top + ph * (1 - (y - lo) / (hi - lo))
b = []
for t in [0.5, 0.6, 0.7, 0.8, 0.9, 1.0]:
    b.append(f'<line x1="{left}" y1="{Y(t)}" x2="{left+pw}" y2="{Y(t)}" stroke="{GRID}"/><text x="{left-8}" y="{Y(t)+4}" font-size="11" fill="{INK2}" text-anchor="end">{t:.0%}</text>')
for x in xs:
    b.append(f'<text x="{X(x)}" y="{top+ph+18}" font-size="11" fill="{INK2}" text-anchor="middle">{x:g}</text>')
b.append(f'<text x="{left+pw/2}" y="{top+ph+38}" font-size="12" fill="{INK2}" text-anchor="middle">Hard-to-staff incentive (added to applicants’ score; 1 ≈ cancels the default aversion)</text>')
for hts, col, name in [(False, BLUE, "Other schools"), (True, ORANGE, "Hard-to-staff")]:
    pts = [(x, agg[(x, hts)][0] / agg[(x, hts)][1]) for x in xs]
    b.append(f'<polyline fill="none" stroke="{col}" stroke-width="2" points="{" ".join(f"{X(x)},{Y(y)}" for x, y in pts)}"/>')
    for x, y in pts:
        b.append(f'<g><title>{name}, incentive {x:g}: {y:.1%} filled</title><circle cx="{X(x)}" cy="{Y(y)}" r="12" fill="transparent"/>'
                 f'<circle cx="{X(x)}" cy="{Y(y)}" r="4" fill="{col}" stroke="{SURF}" stroke-width="2"/></g>')
    b.append(f'<text x="{X(xs[-1])+10}" y="{Y(pts[-1][1])+4}" font-size="12" fill="{INK}">{name} {pts[-1][1]:.0%}</text>')
open(f"{OUT}/policy-hts-incentive.svg", "w").write(svg(w, h, "".join(b), "An incentive shifts fills toward hard-to-staff schools",
     "Share of seats filled vs. size of a hard-to-staff incentive · 500 applicants, 100 trials per point"))

# summary numbers for the README
same = sum(r["rank_a"] == r["rank_v"] for r in app) / len(app)
elig0 = sum(r["list"] == 0 for r in app) / len(app)
print(json.dumps({"trials": trials, "same_rank_both_sides": same, "eligible_for_nothing": elig0,
                  "fill": sum(r["filled"] for r in vac) / sum(r["seats"] for r in vac),
                  "sweep": {f"{x:g}": [round(agg[(x, False)][0]/agg[(x, False)][1], 3), round(agg[(x, True)][0]/agg[(x, True)][1], 3)] for x in xs}}))
