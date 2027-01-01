// The home page's headline numbers, read from a prepared comparison so they
// are never out of step with the "Try it" page.
// Prepared data: embedded in the page by site/scripts/build.mjs, or fetched
// when the sources are served as they are.
async function data(name) {
  const embedded = document.getElementById(`data-${name}`);
  return embedded ? JSON.parse(embedded.textContent) : (await fetch(`${name}.json`)).json();
}
const c = await data("headline");
const [m, r] = [c.matched, c.random];
const miles = (km) => (km * 0.621371).toFixed(1);
const tiles = [
  [m.first_choice, r.first_choice, "teachers placed at their first choice"],
  [`${miles(m.mean_distance_km)} mi`, `${miles(r.mean_distance_km)} mi`, "average trip from home to school"],
  [m.applicants_with_a_better_offer, r.applicants_with_a_better_offer, "teachers with a better offer waiting elsewhere"],
];
document.getElementById("headline").replaceChildren(
  ...tiles.map(([ours, random, what]) => {
    const tile = document.createElement("div");
    tile.className = "tile";
    const v = document.createElement("div");
    v.className = "v";
    const vs = document.createElement("small");
    vs.textContent = ` vs ${random} at random`;
    v.append(String(ours), vs);
    const k = document.createElement("div");
    k.className = "k";
    k.textContent = what;
    tile.append(v, k);
    return tile;
  }));
document.getElementById("headline-note").textContent =
  `A mock pool of ${c.teachers} teachers and ${c.seats} seats in real NYC schools. Matched placed ${m.matched} teachers; filling seats at random from qualified teachers placed ${r.matched}.`;
