// Compile the site: each page in <src> becomes one self-contained HTML file
// in <out>, with its stylesheet, its scripts and the JSON it reads inlined.
//
//   node site/scripts/build.mjs site/src site/dist
//
// A page and its script can then never be out of step (a browser or CDN
// cannot pair a new page with an old cached script), and the pages open
// straight from disk. No dependencies.
import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [src, out] = process.argv.slice(2);
const read = (name) => readFileSync(join(src, name), "utf8");
// Text placed inside <script> or <style> must not close the element early.
const safe = (text) => text.replaceAll("</", "<\\/").replaceAll("<!--", "<\\!--");

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
for (const page of readdirSync(src).filter((f) => f.endsWith(".html"))) {
  let html = read(page);
  html = html.replace(/<link rel="stylesheet" href="([\w.-]+\.css)">/g, (_, css) => `<style>\n${read(css)}</style>`);
  html = html.replace(/<script type="module" src="([\w.-]+\.js)"><\/script>/g, (_, js) => {
    const code = read(js);
    // Every `data("name")` the script asks for is embedded as JSON.
    const names = [...new Set([...code.matchAll(/\bdata\("([\w-]+)"\)/g)].map((m) => m[1]))];
    const embedded = names.map((n) => `<script type="application/json" id="data-${n}">${safe(read(`${n}.json`).trim())}</script>\n`);
    return `${embedded.join("")}<script type="module">\n${safe(code)}</script>`;
  });
  const left = html.match(/(?:src|href)="(?!https?:|#)[^"]+\.(?:js|css|json)"/);
  if (left) throw new Error(`${page}: ${left[0]} was not inlined`);
  writeFileSync(join(out, page), html);
  console.log(`${page}  ${(html.length / 1024).toFixed(0)} KB`);
}
writeFileSync(join(out, ".nojekyll"), "");
