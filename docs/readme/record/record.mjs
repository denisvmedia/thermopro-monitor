// Records the web page for the README: real clicks in headless Chrome, on the
// made-up home of serve.sh.
//
//   node docs/readme/record/record.mjs OUT [hero wear outfits plan phone screens]
//
// Needs Chrome (or $CHROME) and img2webp of libwebp. $HOME_HOST is where
// serve.sh runs (default 127.0.0.1), and $HOME_TZ its time zone. With $FRAMES
// it keeps the pictures of an animation in that folder, with the arguments for
// img2webp next to them, to encode them on a faster computer.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../../.."), out = resolve(process.argv[2] ?? join(root, "docs/readme"));
const wanted = process.argv.slice(3), host = process.env.HOME_HOST ?? "127.0.0.1", work = mkdtempSync(join(tmpdir(), "record-"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
mkdirSync(out, { recursive: true });

// The page and the pictures of this checkout, the data of a server.
let port = 18110;
const server = createServer(async (req, res) => {
  const path = req.url.split("?")[0], figure = path.match(/^\/figures\/([a-z-]+\.webp)$/);
  const send = (type, body) => (res.writeHead(200, { "content-type": type }), res.end(body));
  if (path === "/") return send("text/html; charset=utf-8", readFileSync(join(root, "web/index.html")));
  if (figure) return send("image/webp", readFileSync(join(root, "core/figures", figure[1])));
  try {
    // Another weather is another server; the home stays the same.
    const from = path === "/api/weather" ? port : 18110, r = await fetch(`http://${host}:${from}${req.url}`);
    res.writeHead(r.status, { "content-type": r.headers.get("content-type") ?? "text/plain" });
    res.end(Buffer.from(await r.arrayBuffer()));
  } catch { res.writeHead(502).end(); }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;

const chromePath = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "/usr/bin/chromium"].find((p) => p && existsSync(p));
const chrome = spawn(chromePath, ["--headless=new", "--hide-scrollbars", "--no-first-run", "--remote-debugging-port=0", `--user-data-dir=${join(work, "chrome")}`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const late = (what) => new Promise((_, no) => setTimeout(() => no(new Error(`${what} takes too long`)), 40_000).unref());
const url = await Promise.race([late("Chrome"), new Promise((ok) => { let b = ""; chrome.stderr.on("data", (d) => { b += d; const m = b.match(/listening on (ws:\S+)/); if (m) ok(m[1]); }); })]);
const ws = new WebSocket(url); await new Promise((r) => (ws.onopen = r));
let id = 0; const waiting = {};
ws.onmessage = (m) => { const d = JSON.parse(m.data); waiting[d.id]?.(d); delete waiting[d.id]; };
const call = (method, params = {}, sessionId) => Promise.race([late(method), new Promise((ok, no) => { waiting[++id] = (d) => (d.error ? no(new Error(`${method}: ${d.error.message}`)) : ok(d.result)); ws.send(JSON.stringify({ id, method, params, sessionId })); })]);
const { targetId } = await call("Target.createTarget", { url: "about:blank" }), { sessionId } = await call("Target.attachToTarget", { targetId, flatten: true });
const send = (method, params) => call(method, params, sessionId);
await send("Page.enable"); await send("Runtime.enable");
if (process.env.HOME_TZ) await send("Emulation.setTimezoneOverride", { timezoneId: process.env.HOME_TZ });
const run = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
};

let frames = [], clip, at = [640, 900];
async function open(width, height, scale) {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: width < 600 });
  await send("Page.navigate", { url: base });
  for (let i = 0; i < 100 && !(await run("!!window.thermopro?.ready").catch(() => false)); i++) await sleep(150);
  await run(`(document.querySelector('[data-room="kitchen"]') ?? document.body).dispatchEvent(new MouseEvent("click", { bubbles: true }))`);
  await sleep(1500);
  [frames, clip, at] = [[], { x: 0, y: 0, width, height, scale: 1 }, [width * 0.62, height * 0.55]];
}
// A pointer that is in the pictures.
const pointer = () => run(`(() => { const p = document.createElement("div"); p.id = "pointer"; p.innerHTML = '<svg width="26" height="30" viewBox="0 0 26 30"><path d="M3 2v21l5.6-5 3.7 8.6 4.4-1.9-3.7-8.4 7.6-.6z" fill="#fff" stroke="#0b1220" stroke-width="1.8" stroke-linejoin="round"/></svg>'; p.style.cssText = "position:fixed;z-index:99;left:0;top:0;pointer-events:none;filter:drop-shadow(0 2px 4px rgba(0,0,0,.5))"; document.body.append(p); p.style.transform = "translate(${at[0]}px,${at[1]}px)"; })()`);
const mouse = (type, more = {}) => send("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], ...more });
async function shot(ms) {
  const { data } = await send("Page.captureScreenshot", { format: "png", clip });
  const last = frames.at(-1);
  if (last?.data === data) last.ms += ms; else frames.push({ data, ms });
}
const center = (sel) => run(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
async function glide(to, steps = 9) {
  const from = at;
  for (let i = 1; i <= steps; i++) {
    const k = i / steps, e = k * k * (3 - 2 * k);
    at = [from[0] + (to[0] - from[0]) * e, from[1] + (to[1] - from[1]) * e];
    await run(`document.querySelector("#pointer").style.transform = "translate(${at[0]}px,${at[1]}px)"`);
    await mouse("mouseMoved"); await shot(40);
  }
}
async function click(sel, hold) {
  await glide(await center(sel));
  await mouse("mousePressed", { button: "left", clickCount: 1 }); await mouse("mouseReleased", { button: "left", clickCount: 1 });
  await sleep(500); await shot(hold);
}
function save(name, quality = 72) {
  const keep = process.env.FRAMES, folder = keep ? resolve(keep) : work;
  const files = frames.flatMap((f, i) => { const p = `${name}-${i}.png`; writeFileSync(join(folder, p), Buffer.from(f.data, "base64")); return ["-d", String(f.ms), p]; });
  const args = ["-loop", "0", "-lossy", "-q", String(quality), "-m", "4", ...files, "-o", keep ? `${name}.webp` : join(out, `${name}.webp`)];
  if (keep) writeFileSync(join(folder, `${name}.args`), args.join("\n")); else execFileSync("img2webp", args, { cwd: folder, stdio: "ignore" });
  console.log(`${name}: ${frames.length} pictures, ${(frames.reduce((a, f) => a + f.ms, 0) / 1000).toFixed(1)} s`);
}
async function still(name) {
  const { data } = await send("Page.captureScreenshot", { format: "png", clip });
  writeFileSync(join(out, `${name}.png`), Buffer.from(data, "base64")); console.log(`${name}.png`);
}

const scenes = {
  // The whole page: a day on the slider, the clothes, the tips.
  async hero() {
    await open(1280, 860, 1.25); await pointer(); await shot(900);
    const track = await run(`(() => { const r = document.querySelector("#scrub").getBoundingClientRect(); return [r.x, r.width, r.y + r.height / 2]; })()`);
    const x = (k) => [track[0] + 8 + (track[1] - 16) * k, track[2]];
    await glide(x(1)); await mouse("mousePressed", { button: "left", clickCount: 1 });
    const drag = async (from, to, steps, ms) => {
      for (let i = 1; i <= steps; i++) {
        at = x(from + ((to - from) * i) / steps);
        await run(`document.querySelector("#pointer").style.transform = "translate(${at[0]}px,${at[1]}px)"`);
        await mouse("mouseMoved", { button: "left", buttons: 1 }); await sleep(30); await shot(ms);
      }
    };
    await drag(1, 0, 14, 45); await drag(0, 1, 46, 70);
    await mouse("mouseReleased", { button: "left", clickCount: 1 }); await sleep(400); await shot(700);
    await click("#outdoor", 2600); await click("#comfort .cx", 300);
    await click("#tips", 2400); await click("#comfort .cx", 300);
    await click('[data-layer="h"]', 1500); await click('[data-layer="t"]', 900);
    save("hero");
  },
  // Only the card with the clothes, while the weather changes.
  async wear() {
    port = 18111; await open(420, 900, 2);
    await send("Emulation.setDeviceMetricsOverride", { width: 700, height: 1000, deviceScaleFactor: 2, mobile: false }); await sleep(300);
    await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    await run(`(() => { const s = document.createElement("style"); s.textContent = "html,body{background:none!important}.app{visibility:hidden}#comfort{visibility:visible;position:fixed!important;left:10px!important;top:10px!important;max-height:none!important;box-shadow:none!important}#comfort .cx,#comfort .src,#comfort .cfact{display:none!important}"; document.head.append(s); openComfort("outdoor"); })()`);
    let tall = 0;
    const boxes = [];
    for (const p of [1, 2, 3, 4, 5, 6, 7, 8, 7, 5, 3]) {
      port = 18110 + p;
      await run(`loadWeather().then(() => { drawCard(); return Promise.all([...document.images].map((i) => i.decode().catch(() => {}))); })`); await sleep(150);
      tall = Math.max(tall, await run(`document.querySelector("#comfort").offsetHeight`)); boxes.push(p);
    }
    clip = { x: 4, y: 4, width: 332, height: tall + 12, scale: 1 };
    for (const p of boxes) {
      port = 18110 + p;
      await run(`loadWeather().then(() => { drawCard(); return Promise.all([...document.images].map((i) => i.decode().catch(() => {}))); })`); await sleep(200); await shot(p === 1 || p === 8 ? 1500 : 1100);
    }
    save("wear", 80); port = 18110; await send("Emulation.setDefaultBackgroundColorOverride", {});
  },
  // All outfits side by side.
  async outfits() {
    const all = [["hot-sunglasses", "26° and up"], ["warm", "from 20°"], ["mild-umbrella", "from 14°"], ["cool", "from 8°"], ["raincoat", "storm"], ["chilly", "from 2°"], ["cold-umbrella", "from −6°"], ["freezing", "below"]];
    await open(1280, 400, 1.5);
    await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    await run(`(() => { document.body.innerHTML = ${JSON.stringify(`<div id="all">${all.map(([n, t]) => `<figure><img src="figures/${n}.webp"><figcaption>${t}</figcaption></figure>`).join("")}</div>`)}; const s = document.createElement("style"); s.textContent = "html,body{background:none!important;margin:0;padding:0}#all{box-sizing:border-box;width:1280px;display:flex;gap:6px;align-items:flex-end;padding:26px 24px 20px;border-radius:26px;background:linear-gradient(90deg,#ff9a56,#ffd166 24%,#8fddb0 44%,#6cc3f5 66%,#5b6fd0 86%,#4a4fa8)}figure{margin:0;flex:1;text-align:center}figure img{width:146px;display:block;margin:0 auto 10px}figcaption{font:700 15px system-ui;color:#0e1622;background:rgba(255,255,255,.82);border-radius:99px;padding:4px 0;margin:0 14px}"; document.head.append(s); return Promise.all([...document.images].map((i) => i.decode())); })()`);
    await sleep(200);
    const h = await run(`document.querySelector("#all").offsetHeight`); clip = { x: 0, y: 0, width: 1280, height: h, scale: 1 };
    await still("outfits"); await send("Emulation.setDefaultBackgroundColorOverride", {});
  },
  // The plan with the card of the stuffy kitchen.
  async plan() {
    await open(1280, 860, 2); await run(`openComfort("kitchen")`); await sleep(500);
    const box = await run(`(() => { const r = document.querySelector(".map").getBoundingClientRect(), p = document.querySelector("#plan").getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: p.bottom - r.y + 1 }; })()`);
    clip = { ...box, scale: 1 }; await still("plan");
  },
  async phone() { await open(390, 844, 2); await still("phone"); },
  // The apps in one picture, from the screenshots in $SCREENS.
  async screens() {
    if (!process.env.SCREENS) return console.log("screens: set SCREENS to a folder with mac.png, iphone.png and android.png");
    const image = (n) => `data:image/png;base64,${readFileSync(join(process.env.SCREENS, n)).toString("base64")}`;
    const html = readFileSync(join(root, "docs/readme/record/screens.html"), "utf8").replace(/src="([a-z]+\.png)"/g, (_, n) => `src="${image(n)}"`);
    await open(1280, 790, 1.5); await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    const { frameTree } = await send("Page.getFrameTree"); await send("Page.setDocumentContent", { frameId: frameTree.frame.id, html });
    await run("Promise.all([...document.images].map((i) => i.decode()))"); await sleep(300);
    await still("screens"); await send("Emulation.setDefaultBackgroundColorOverride", {});
  },
};
try {
  for (const [name, scene] of Object.entries(scenes)) if (!wanted.length || wanted.includes(name)) await scene();
} finally {
  chrome.kill(); server.close(); rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
process.exit(0);
