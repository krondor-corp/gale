"""Build the site's NYC borough outlines from NYC Open Data.

    uv run --no-project scripts/borough_outlines.py

Fetches the Borough Boundaries GeoJSON, drops islets, simplifies each ring
(Douglas-Peucker) and writes `site/src/nyc-boroughs.json`: per borough, its
name and rings of `[lon, lat]` rounded to four decimals (about 10 m). The
playground's map draws these; nothing in the engine reads them.
"""

import json
import urllib.request
from pathlib import Path

URL = "https://data.cityofnewyork.us/resource/gthc-hcne.geojson"
OUT = Path(__file__).resolve().parent.parent / "site" / "src" / "nyc-boroughs.json"
# Degrees. A ring is kept when its bounding box is wider or taller than
# MIN_SPAN; points closer than TOLERANCE to the simplified line are dropped.
MIN_SPAN = 0.012
TOLERANCE = 0.0006


def simplify(ring: list[list[float]], tolerance: float) -> list[list[float]]:
    """Douglas-Peucker, iteratively, keeping the first and last points."""
    keep = [False] * len(ring)
    keep[0] = keep[-1] = True
    stack = [(0, len(ring) - 1)]
    while stack:
        a, b = stack.pop()
        (ax, ay), (bx, by) = ring[a], ring[b]
        dx, dy = bx - ax, by - ay
        length = (dx * dx + dy * dy) ** 0.5
        worst, at = 0.0, None
        for i in range(a + 1, b):
            px, py = ring[i]
            if length == 0:
                d = ((px - ax) ** 2 + (py - ay) ** 2) ** 0.5
            else:
                d = abs(dy * (px - ax) - dx * (py - ay)) / length
            if d > worst:
                worst, at = d, i
        if at is not None and worst > tolerance:
            keep[at] = True
            stack += [(a, at), (at, b)]
    return [p for p, k in zip(ring, keep) if k]


def main() -> None:
    req = urllib.request.Request(URL, headers={"User-Agent": "gale-data-refresh"})
    with urllib.request.urlopen(req, timeout=60) as resp:
        features = json.load(resp)["features"]

    boroughs = []
    for feature in sorted(features, key=lambda f: f["properties"]["borocode"]):
        rings = []
        for polygon in feature["geometry"]["coordinates"]:
            outer = polygon[0]
            lons, lats = [p[0] for p in outer], [p[1] for p in outer]
            if max(max(lons) - min(lons), max(lats) - min(lats)) < MIN_SPAN:
                continue
            # Split the closed ring in two so its ends are not collapsed.
            half = len(outer) // 2
            ring = simplify(outer[: half + 1], TOLERANCE)[:-1] + simplify(outer[half:], TOLERANCE)
            rings.append([[round(x, 4), round(y, 4)] for x, y in ring])
        boroughs.append({"name": feature["properties"]["boroname"], "rings": rings})

    OUT.write_text(json.dumps({"source": URL, "boroughs": boroughs}, separators=(",", ":")) + "\n")
    points = sum(len(r) for b in boroughs for r in b["rings"])
    print(f"Wrote {len(boroughs)} boroughs, {points} points to {OUT}")


if __name__ == "__main__":
    main()
