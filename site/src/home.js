// The home page's headline numbers, read from a prepared comparison so they
// are never out of step with the "Try it" page.
// Prepared data: embedded in the page by site/scripts/build.mjs, or fetched
// when the sources are served as they are.
async function data(name) {
  const embedded = document.getElementById(`data-${name}`);
  return embedded ? JSON.parse(embedded.textContent) : (await fetch(`${name}.json`)).json();
}
const c = await data("headline");
const q = c.quality;
const miles = (km) => (km * 0.621371).toFixed(1);
const tiles = [
  [q.first_choice, ` of ${q.matched}`, "placed teachers got their first choice"],
  [`${miles(q.mean_distance_km)} mi`, "", "average trip from home to school"],
  [q.blocking_pairs, "", "teachers who would rather be at a school that would rather have them"],
];
document.getElementById("headline").replaceChildren(
  ...tiles.map(([value, of, what]) => {
    const tile = document.createElement("div");
    tile.className = "tile";
    const v = document.createElement("div");
    v.className = "v";
    const small = document.createElement("small");
    small.textContent = of;
    v.append(String(value), small);
    const k = document.createElement("div");
    k.className = "k";
    k.textContent = what;
    tile.append(v, k);
    return tile;
  }));
document.getElementById("headline-note").textContent =
  `From a mock pool of ${c.teachers} teachers and ${c.seats} seats in real NYC schools, ${q.matched} placed.`;
