// Open the compiled site in headless Chrome, straight from disk, click
// through every page and fail on any script error or missing result.
//
//   node site/scripts/check-site.mjs site/dist
//
// Needs Chrome or Chromium (set CHROME to its path if it is not found) and
// Node 22 or later. No dependencies: it speaks the DevTools protocol itself.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const dist = resolve(process.argv[2] ?? "site/dist");
const chrome = [
  process.env.CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].find((p) => p && existsSync(p));
if (!chrome) throw new Error("Chrome not found; set CHROME to its path");

const profile = mkdtempSync(join(tmpdir(), "gale-site-check-"));
const browser = spawn(chrome, ["--headless=new", "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const endpoint = await new Promise((done, fail) => {
  let err = "";
  browser.stderr.on("data", (chunk) => {
    err += chunk;
    const m = err.match(/DevTools listening on (ws:\/\/\S+)/);
    if (m) done(m[1]);
  });
  browser.on("exit", () => fail(new Error(`Chrome exited:\n${err}`)));
});

const ws = new WebSocket(endpoint);
await new Promise((done) => ws.addEventListener("open", done));
let nextId = 0;
const waiting = new Map();
const problems = [];
ws.addEventListener("message", ({ data }) => {
  const msg = JSON.parse(data);
  if (msg.id && waiting.has(msg.id)) {
    const { done, fail } = waiting.get(msg.id);
    waiting.delete(msg.id);
    msg.error ? fail(new Error(msg.error.message)) : done(msg.result);
  } else if (msg.method === "Runtime.exceptionThrown") {
    const d = msg.params.exceptionDetails;
    problems.push(`script error: ${d.exception?.description ?? d.text}`);
  } else if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") {
    problems.push(`console.error: ${msg.params.args.map((a) => a.value ?? a.description).join(" ")}`);
  }
});
const send = (method, params = {}, sessionId) =>
  new Promise((done, fail) => {
    const id = ++nextId;
    waiting.set(id, { done, fail });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });

const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
await send("Runtime.enable", {}, sessionId);
await send("Page.enable", {}, sessionId);

// Run `body` (an async function body) in the page and return its value.
async function inPage(body) {
  const { result, exceptionDetails } = await send("Runtime.evaluate",
    { expression: `(async () => { ${HELPERS}\n${body} })()`, awaitPromise: true, returnByValue: true }, sessionId);
  if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
  return result.value;
}
const HELPERS = `
  const $ = (q) => document.querySelector(q);
  const all = (q) => [...document.querySelectorAll(q)];
  const click = (el) => el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const expect = (ok, what) => { if (!ok) throw new Error("expected " + what); };
`;
async function open(page) {
  await send("Page.navigate", { url: pathToFileURL(join(dist, page)).href }, sessionId);
  await inPage(`while (document.readyState !== "complete") await sleep(20); await sleep(300);`);
}

const PAGES = {
  "index.html": `
    expect(all("#headline .tile").length === 3, "three headline tiles");
    expect(/vs \\d+ at random/.test($("#headline").textContent), "headline numbers");
    expect(/\\d+ teachers and \\d+ seats/.test($("#headline-note").textContent), "the pool's size");`,
  "how.html": `
    expect(all("#walk-svg *").length > 10, "the walkthrough drawing");
    for (let i = 0; i < 3; i++) click($("#walk-next"));
    expect($("#walk-log").textContent.length > 20, "a log after stepping");
    click($('[data-proposer="employers"]'));
    click($("#walk-next"));
    expect($("#walk-log").textContent.length > 20, "a log with schools asking first");`,
  "playground.html": `
    expect(all("#scoreboard tbody tr").length === 4, "four measures");
    expect(all("#map .boro").length === 5, "five boroughs");
    expect(all("#map .home").length > 100, "teachers' homes on the map");
    const final = all("#map .trip").length;
    expect(final > 50, "placement lines on the map");
    expect(all("#applicants tbody tr").length === all("#map .home").length, "a table row per teacher");

    // Replay the match from the start.
    click($("#start"));
    expect(all("#map .trip").length === 0, "an empty map at the start");
    click($("#next"));
    expect(/^Round 1 of/.test($("#step").textContent), "round 1 after Next, got: " + $("#step").textContent);
    const round1 = all("#map .trip").length;
    expect(round1 > 0, "lines after round 1");
    click($("#play"));
    await sleep(2200);
    expect(/^Round [3-9]/.test($("#step").textContent), "Play to advance, got: " + $("#step").textContent);
    click($("#play"));
    click($("#back"));

    // The random draw, replayed to its end.
    click($('[data-outcome="random"]'));
    expect(/random/.test($("#board-title").textContent), "the random view");
    expect(/^Done in \\d+ turns/.test($("#step").textContent), "the random result, got: " + $("#step").textContent);
    click($("#start"));
    click($("#play"));
    await sleep(1500);
    expect(/^Turn \\d+ of/.test($("#step").textContent), "turns to play, got: " + $("#step").textContent);
    click($("#play"));

    // Select a teacher with a better offer, on the map, then a school.
    click($('[data-outcome="random"]'));
    const mover = all("#applicants tbody tr").findIndex((tr) => tr.querySelector(".mark.better"));
    expect(mover >= 0, "a teacher with a better offer");
    click(all("#map .home")[mover]);
    expect(/^Teacher \\d+$/.test($("#detail h3").textContent), "a teacher in the detail panel, got: " + $("#detail h3")?.textContent);
    expect(all("#map .rather").length > 0, "dashed lines to the schools they would rather have");
    expect(all("#detail .mark.better").length > 0, "their list marked");
    expect(/Status/.test($("#detail .profile").textContent) && /Certified in/.test($("#detail .profile").textContent), "the teacher's profile");
    expect($("#detail blockquote").textContent.length > 20, "the teacher's statement");
    expect(/Their preferences/.test($("#detail").textContent), "the teacher's ranked preferences");
    click($("#map .school"));
    expect(/ at /.test($("#detail h3").textContent), "a seat in the detail panel");
    expect(/Students/.test($("#detail .profile").textContent), "the school's profile");
    expect(/The school's preferences/.test($("#detail").textContent), "the school's ranked preferences");
    click($('[data-outcome="deferred_acceptance"]'));
    expect(all("#map .trip").length === final, "the matched result again");`,
};

let failed = false;
for (const [page, checks] of Object.entries(PAGES)) {
  problems.length = 0;
  try {
    await open(page);
    await inPage(checks);
  } catch (e) {
    problems.push(e.message);
  }
  for (const a of await inPage(`return all('a[href$=".html"]').map((a) => a.getAttribute("href"));`).catch(() => [])) {
    if (!existsSync(join(dist, a))) problems.push(`link to missing page ${a}`);
  }
  console.log(`${problems.length ? "FAIL" : "ok  "}  ${page}`);
  for (const p of problems) console.log(`      ${p}`);
  failed ||= problems.length > 0;
}

ws.close();
browser.kill();
await new Promise((done) => browser.on("exit", done));
rmSync(profile, { recursive: true, force: true });
process.exit(failed ? 1 : 0);
