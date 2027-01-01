// Looks for flicker in the browser game: pixels that jump and jump back from one frame to the next.
//
//   scripts/igpu-only/run.sh node scripts/flicker.mjs PLAN.json     (its fields: `o` and `view`)
//
// It plays a saved match in a build (`dist/web/play`, or any other one, old ones too) and holds the
// page's clock: every frame is asked for, lasts exactly as long as the plan says and is read back whole.
// So two builds see the same frames, and a key held for a fifth of a millisecond a frame moves the
// camera by less than a pixel. A pixel flickers in a frame when it changed by `least` or more (of 255)
// and by as much back again in the next; an edge that moves across it changes it once. Printed are such
// pixels in a million, per frame; OUT/NAME.png is a picture with where they were in red.
//
// Needs playwright-core (PLAYWRIGHT: the folder it is in) and a Chromium (CHROMIUM: its program).
import { createRequire } from 'node:module';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

const here = path.resolve(import.meta.dirname, '..');
const { chromium } = createRequire((process.env.PLAYWRIGHT ?? `${here}/node_modules`) + '/')('playwright-core');
const plan = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const o = {
  play: 'dist/web/play', // the build
  maps: null, // where its maps are, if not in the build
  save: null, // the saved match (.g2sv)
  out: 'flicker', // folder for the pictures
  w: 1280, h: 720, dpr: 1,
  shrink: 1, // each so many pixels each way count as one: with dpr 4 and this 4, the picture as it should be
  settings: 'quality high', // lines of the settings file
  query: '', // of the page's address
  least: 10,
  size: [400, 400], // the map's, in world units
  views: [], // what to look at, one after the other
  ...plan,
};
const view = {
  name: 'view',
  at: null, // where on the map; else the camera stays
  zoom: 0, // turns of the wheel from the default view, out of it if above 0
  paused: true,
  keys: [], // held while it is filmed: ArrowRight, KeyE, ...
  wheel: 0, // one turn of the wheel as it begins: a slow zoom
  dt: 16.667, // how long a frame is for the game, in ms
  frames: 24,
  rest: false, // after each frame the clock stands: what then still changes was the motion's own (`lag`)
  keep: 0, // so many frames are written as pictures
  lead: 2, // frames before the first that counts
  sweep: null, // [name, from, step]: put into `window` before each frame, a switch on the move
  set: {}, // put into `window` before: the switches of a trial build
};
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const server = http.createServer((q, r) => {
  const p = decodeURIComponent(new URL(q.url, 'http://x').pathname).replace(/\/$/, '/index.html');
  const f = o.maps && p.startsWith('/maps/') ? path.join(o.maps, p.slice(5)) : path.join(o.play, p);
  fs.readFile(f, (e, b) => {
    r.writeHead(e ? 404 : 200, { 'content-type': types[path.extname(f)] ?? 'application/octet-stream' });
    r.end(b);
  });
}).listen(0);

function png(file, w, h, rgba) {
  const chunk = (name, data) => {
    const body = Buffer.concat([Buffer.from(name), data]);
    const size = Buffer.alloc(4), sum = Buffer.alloc(4);
    size.writeUInt32BE(data.length);
    sum.writeUInt32BE(zlib.crc32(body) >>> 0);
    return Buffer.concat([size, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0);
  head.writeUInt32BE(h, 4);
  head.set([8, 6, 0, 0, 0], 8);
  const rows = Buffer.alloc(h * (w * 4 + 1));
  for (let y = 0; y < h; y++) rows.set(rgba.subarray(y * w * 4, (y + 1) * w * 4), y * (w * 4 + 1) + 1);
  const parts = [chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(rows, { level: 1 })), chunk('IEND', Buffer.alloc(0))];
  fs.writeFileSync(file, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), ...parts]));
}

// In the page: the clock and the eye.
function inside([save, settings, shrink]) {
  if (save) localStorage.setItem('half-past-zero:generals2/saves/save-1.g2sv', `${Date.now()}:${save}`);
  localStorage.setItem('half-past-zero:generals2/settings', `${Date.now()}:${settings}\n`);
  if (devicePixelRatio !== 1) delete ResizeObserverEntry.prototype.devicePixelContentBoxSize;
  const clock = performance.now.bind(performance), raf = requestAnimationFrame.bind(window);
  let ahead = 0, held = null, ids = 0, queue = new Map();
  performance.now = () => held ?? clock() + ahead;
  window.requestAnimationFrame = (f) => { queue.set(++ids, f); return ids; };
  window.cancelAnimationFrame = (id) => queue.delete(id);
  const turn = (t) => { const now = queue; queue = new Map(); for (const f of now.values()) f(t); };
  const live = () => { if (held === null) turn(performance.now()); raf(live); };
  raf(live);
  const context = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (kind, x) {
    return context.call(this, kind, kind === 'webgl2' ? { ...x, preserveDrawingBuffer: true } : x);
  };
  const beat = () => new Promise((r) => { const c = new MessageChannel(); c.port1.onmessage = r; c.port2.postMessage(0); });
  const eye = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const see = () => {
    const game = document.getElementById('game');
    if (eye.canvas.width !== game.width || eye.canvas.height !== game.height) [eye.canvas.width, eye.canvas.height] = [game.width, game.height];
    eye.drawImage(game, 0, 0);
    const { data, width, height } = eye.getImageData(0, 0, game.width, game.height);
    if (shrink === 1) return { data, width, height };
    const [w, h] = [width / shrink | 0, height / shrink | 0], small = new Uint8ClampedArray(w * h * 4);
    for (let y = 0, i = 0; y < h; y++) for (let x = 0; x < w; x++) for (let c = 0; c < 4; c++, i++) {
      let sum = 0;
      for (let b = 0; b < shrink; b++) for (let a = 0, p = ((y * shrink + b) * width + x * shrink) * 4 + c; a < shrink; a++, p += 4) sum += data[p];
      small[i] = sum / shrink / shrink;
    }
    return { data: small, width: w, height: h };
  };
  const text = (bytes) => { let s = ''; for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768)); return btoa(s); };
  window.eyeHold = () => { held ??= clock() + ahead; };
  window.eyeFree = () => { ahead = held - clock(); held = null; };
  window.eyeStep = async (dt) => { held += dt; turn(held); await beat(); await beat(); };
  window.eyeFilm = async ({ frames, dt, keep, lead, least, rest, sweep }) => {
    for (let k = 0; k < lead; k++) await eyeStep(dt);
    const kept = []; let last = null, was = null, count = null, sum = 0, hits = 0, moved = 0, worst = 0, w = 0, h = 0, n = 0; const each = [], lags = [], per = (x, m) => +(x / n / m * 1e6).toFixed(1);
    for (let k = 0; k < frames; k++) {
      if (sweep) window[sweep[0]] = sweep[1] + sweep[2] * k;
      await eyeStep(dt);
      const { data, width, height } = see();
      if (k < keep) kept.push(text(data));
      if (width !== w || height !== h) [w, h, n, last, was, count] = [width, height, width * height, null, null, new Uint16Array(width * height)];
      const now = new Int16Array(n), step_ = new Int16Array(n); let changed = 0, back = 0;
      for (let i = 0, p = 0; i < n; i++, p += 4) {
        now[i] = (data[p] * 2 + data[p + 1] * 5 + data[p + 2]) >> 3;
        if (!last) continue;
        const d = step_[i] = now[i] - last[i], a = Math.abs(d);
        if (a >= least) changed++;
        if (was && a >= least && d * was[i] < 0 && Math.abs(was[i]) >= least) { back++; count[i]++; sum += Math.min(a, Math.abs(was[i])); }
      }
      if (last) { moved += changed; was = step_; }
      hits += back; worst = Math.max(worst, back); each.push(back);
      last = now;
      if (rest) {
        // Every picture comes a frame after its clock, so the first of these still is the moving one.
        const seen = [];
        for (let j = 0; j < 5; j++) { await eyeStep(0); seen.push(see().data); }
        const late = seen.slice(0, 4).map((data) => {
          let n_ = 0;
          for (let i = 0, p = 0, q = seen[4]; i < n; i++, p += 4) {
            if (Math.abs((data[p] - q[p]) * 2 + (data[p + 1] - q[p + 1]) * 5 + data[p + 2] - q[p + 2]) >= least * 8) { n_++; if (data !== seen[3]) count[i]++; }
          }
          return per(n_, 1);
        });
        lags.push(late);
      }
    }
    const picture = see().data, grid = {};
    for (let i = 0; i < n; i++) {
      const g = (picture[i * 4] + picture[i * 4 + 1] + picture[i * 4 + 2]) / 6, c = count[i];
      picture.set(c ? [255, 255 - Math.min(c * 255 / (frames - 2) * 2, 255), 0, 255] : [g, g, g, 255], i * 4);
      if (c) { const key = `${(i % w) >> 6},${(i / w | 0) >> 6}`; grid[key] = (grid[key] ?? 0) + c; }
    }
    const top = Object.entries(grid).sort((a, b) => b[1] - a[1]).slice(0, 5).map(([k, c]) => [...k.split(',').map((v) => v * 64 + 32), c]);
    return { w, h, back: per(hits, frames - 2), worst: per(worst, 1), by: hits ? Math.round(sum / hits) : 0, moved: per(moved, frames - 1), ...(rest && { lag: lags }), top, each, picture: text(picture), kept };
  };
}

const exe = process.env.CHROMIUM;
const args = ['--use-angle=vulkan', '--enable-features=Vulkan', '--ignore-gpu-blocklist', '--enable-gpu', '--mute-audio', '--disable-gpu-vsync', '--disable-frame-rate-limit'];
const browser = await chromium.launch({ headless: true, args, ...(exe && { executablePath: exe }) });
const began = Date.now(), log = (...a) => console.error(((Date.now() - began) / 1000).toFixed(1).padStart(6), ...a);
let code = 0;
fs.mkdirSync(o.out, { recursive: true });
try {
  const page = await (await browser.newContext({ viewport: { width: o.w, height: o.h }, deviceScaleFactor: o.dpr })).newPage();
  page.setDefaultTimeout(120000);
  await page.route(/youtube/, (r) => r.abort());
  page.on('console', (m) => { if (m.type() === 'error' || /panick|quality|RIG/.test(m.text())) log(m.text().slice(0, 300)); });
  page.on('pageerror', (e) => log('pageerror', e.message.slice(0, 200)));
  const save = o.save && [...fs.readFileSync(o.save)].map((c) => String.fromCharCode(c)).join('');
  await page.addInitScript(inside, [save, o.settings, o.shrink]);
  await page.goto(`http://127.0.0.1:${server.address().port}/${o.query}`);
  log(await page.evaluate(() => { const g = document.createElement('canvas').getContext('webgl2'); return g.getParameter(g.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL); }));
  await page.waitForFunction(() => !document.getElementById('play').disabled);
  await page.click('#play');
  await page.waitForFunction(() => document.getElementById('cover').style.display === 'none');
  await page.waitForTimeout(3000);
  const u = Math.min(o.w / 1280, o.h / 720);
  const click = async (x, y) => { await page.mouse.click((o.w - 1280 * u) / 2 + x * u, (o.h - 720 * u) / 2 + y * u, { delay: 200 }); await page.waitForTimeout(1000); };
  // Load game, the first file, Load.
  for (const at of o.clicks ?? [[122, 543], [600, 158], [1119, 671]]) await click(...at);
  const even = () => page.evaluate(() => new Promise((done) => {
    let last = performance.now(), good = 0;
    const t = (n) => { good = n - last < 250 ? good + 1 : 0; last = n; if (good > 15) done(); else requestAnimationFrame(t); };
    requestAnimationFrame(t);
  }));
  await page.waitForTimeout(2500);
  await even();
  let paused = false, zoom = 0;
  for (const given of o.views) {
    const v = { ...view, ...given };
    await page.evaluate((s) => Object.assign(window, s), v.set);
    if (v.paused !== paused) { await page.keyboard.press('Space', { delay: 100 }); paused = v.paused; }
    if (v.at) {
      const [x, y, side] = [17, 507, 196].map((n) => n * u), most = Math.max(...o.size);
      const off = o.size.map((s) => (most - s) / 2 / most * side);
      await page.mouse.click(x + off[0] + v.at[0] / most * side, o.h - 720 * u + y + off[1] + v.at[1] / most * side, { delay: 100 });
    }
    await page.mouse.move(o.w / 2, o.h * 0.4);
    for (; zoom !== v.zoom; zoom += Math.sign(v.zoom - zoom)) { await page.mouse.wheel(0, 100 * Math.sign(v.zoom - zoom)); await page.waitForTimeout(120); }
    await page.waitForTimeout(v.wait ?? 900);
    // The time since the last frame is used up first, or the camera would go that far in one.
    await page.evaluate(async () => { eyeHold(); for (let k = 0; k < 4; k++) await eyeStep(0); });
    for (const k of v.keys) await page.keyboard.down(k);
    if (v.wheel) await page.mouse.wheel(0, 100 * v.wheel);
    const { picture, kept, each, ...r } = await page.evaluate((v) => eyeFilm(v), { ...v, least: o.least });
    for (const k of v.keys) await page.keyboard.up(k);
    await page.evaluate(() => eyeFree());
    if (v.wheel) zoom += v.wheel;
    png(`${o.out}/${v.name}.png`, r.w, r.h, Buffer.from(picture, 'base64'));
    kept.forEach((f, k) => png(`${o.out}/${v.name}-${String(k).padStart(3, '0')}.png`, r.w, r.h, Buffer.from(f, 'base64')));
    console.log(JSON.stringify({ name: v.name, ...r, ...(v.each && { each }) }));
  }
} catch (e) { log('FAILED', e.message); code = 1; }
await browser.close();
server.close();
process.exit(code);
