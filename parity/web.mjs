// Builds the parity scene of each fixture in the real page, in headless
// Chrome, and compares it with the fixture's scene.json.
//
//   node parity/web.mjs            check every fixture
//   node parity/web.mjs --update   write scene.json from the page
//   node parity/web.mjs NAME ...   only these fixtures
//
// Chrome is found through $CHROME, then the usual install paths.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { diff } from "./diff.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const page = readFileSync(join(here, "../web/index.html"));
const args = process.argv.slice(2);
const update = args.includes("--update");
const names = args.filter((a) => !a.startsWith("--"));
const fixtures = (names.length ? names : readdirSync(join(here, "fixtures"))).sort();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// One fixture at a time: the server answers the page's API calls from the
// fixture's files, whatever the query string.
let current = null;
const server = createServer((req, res) => {
  const path = req.url.split("?")[0];
  if (path === "/") {
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    return res.end(page);
  }
  const m = path.match(/^\/api\/(config|sensors|timeline|ac|history|weather)$/);
  const file = m && join(here, "fixtures", current, "api", m[1] + ".json");
  if (!file || !existsSync(file)) {
    res.writeHead(404);
    return res.end();
  }
  res.writeHead(200, { "content-type": "application/json" });
  res.end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;

const chromePath = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"].find((p) => p && existsSync(p));
if (!chromePath) throw new Error("Chrome not found: set CHROME");
const profile = mkdtempSync(join(tmpdir(), "parity-chrome-"));
const chrome = spawn(chromePath, ["--headless=new", "--no-sandbox", "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const wsURL = await new Promise((resolve, reject) => {
  let buf = "";
  chrome.stderr.on("data", (d) => {
    buf += d;
    const m = buf.match(/DevTools listening on (ws:\/\/\S+)/);
    if (m) resolve(m[1]);
  });
  chrome.on("exit", () => reject(new Error("Chrome exited: " + buf)));
});
const browser = new WebSocket(wsURL);
await new Promise((r) => (browser.onopen = r));
let nextId = 0;
const waiting = {};
browser.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && waiting[d.id]) {
    waiting[d.id](d);
    delete waiting[d.id];
  }
};
const send = (method, params = {}, sessionId) =>
  new Promise((resolve, reject) => {
    const id = ++nextId;
    waiting[id] = (d) => (d.error ? reject(new Error(method + ": " + d.error.message)) : resolve(d.result));
    browser.send(JSON.stringify({ id, method, params, sessionId }));
  });

let failed = 0;
try {
  for (const name of fixtures) {
    current = name;
    const view = JSON.parse(readFileSync(join(here, "fixtures", name, "view.json")));
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    const s = (method, params) => send(method, params, sessionId);
    await s("Page.enable");
    await s("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    // What the person chose earlier, as the page keeps it in localStorage.
    const stored = { layer: view.layer, room: view.sel, range: view.range, layout: view.layout && JSON.stringify(view.layout) };
    await s("Page.addScriptToEvaluateOnNewDocument", {
      source: `if (location.origin === ${JSON.stringify(base.slice(0, -1))}) { localStorage.clear(); for (const [k, v] of Object.entries(${JSON.stringify(stored)})) if (v != null) localStorage.setItem(k, v); }`,
    });
    await s("Page.navigate", { url: base });
    const evaluate = async (expression) => {
      const r = await s("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(`${name}: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
      return r.result.value;
    };
    for (let i = 0; !(await evaluate("!!window.thermopro?.ready")); i++) {
      if (i > 100) throw new Error(`${name}: the page did not start`);
      await sleep(100);
    }
    if (view.idx != null) await evaluate(`thermopro.view({ idx: ${view.idx} })`);
    const got = await evaluate("thermopro.scene()");
    await send("Target.closeTarget", { targetId });
    const file = join(here, "fixtures", name, "scene.json");
    if (update) {
      writeFileSync(file, JSON.stringify(got, null, 1) + "\n");
      console.log(`${name}: written`);
      continue;
    }
    const want = existsSync(file) ? JSON.parse(readFileSync(file)) : null;
    const d = want ? diff(want, got) : ["no scene.json: run with --update"];
    if (d.length) {
      failed++;
      console.log(`${name}: differs from scene.json`);
      for (const line of d.slice(0, 20)) console.log("  " + line);
    } else console.log(`${name}: ok`);
  }
} finally {
  browser.close();
  chrome.kill();
  server.close();
  await sleep(300);
  rmSync(profile, { recursive: true, force: true });
}
process.exit(failed ? 1 : 0);
