// Runs the WebAssembly build in Node and checks it against the native
// fixture (crates/gale-wasm/tests/fixed_seed.json), then times a
// 1,000-applicant run.
//
//   node site/scripts/check-wasm.mjs [path/to/pkg]
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const pkg = resolve(process.argv[2] ?? "site/dist/pkg");
const { initSync, simulate } = await import(pathToFileURL(`${pkg}/gale_wasm.js`));
initSync({ module: readFileSync(`${pkg}/gale_wasm_bg.wasm`) });

const fixture = JSON.parse(readFileSync("crates/gale-wasm/tests/fixed_seed.json", "utf8"));
const result = simulate(fixture.params);

let failed = 0;
for (const [field, expected] of Object.entries(fixture.summary)) {
  const actual = result.summary[field];
  if (actual !== expected) {
    console.error(`summary.${field}: wasm ${actual}, native ${expected}`);
    failed++;
  }
}
if (failed) process.exit(1);
console.log(`wasm matches the native fixture (${Object.keys(fixture.summary).length} fields)`);

const runs = [];
for (let i = 0; i < 5; i++) {
  const t0 = performance.now();
  simulate({ applicants: 1000, seed: i + 1 });
  runs.push(performance.now() - t0);
}
const best = Math.min(...runs);
console.log(`1,000 applicants: ${runs.map((t) => t.toFixed(0)).join(", ")} ms (best ${best.toFixed(0)} ms)`);
if (best > 1000) {
  console.error("a 1,000-applicant run took over a second");
  process.exit(1);
}
