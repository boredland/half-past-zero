// Runs one scene in one of the two browser builds in a headless Chromium, on the integrated Radeon only,
// and prints a line of JSON with its times. For the trial of WebGPU (ticket #97); compare.sh alternates the two.
//
// scripts/igpu-only/run.sh node scripts/webgpu-trial/bench.mjs '{"gpu":"webgpu","site":"dist/web/play","out":"/some/folder"}'
//   gpu       webgl2 | webgpu: what the build at `site` draws with
//   args      the match, as the desktop's flags with | between them (crates/g2-client/src/trial.rs)
//   query     more for the address, e.g. "&cascades=1&shadow=4096"
//   secs      how long to measure, after `settle` seconds
//   vsync     false draws as fast as it goes
//   break     nodevice | lose: how WebGPU fails (lose: 10 s into the match)
//   shot      a name to save a picture under
// PLAYWRIGHT is the node_modules with playwright-core, CHROMIUM the browser.
import { createRequire } from 'node:module';
import os from 'node:os'; import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
const { chromium } = createRequire(`${process.env.PLAYWRIGHT}/`)('playwright-core');
const o = { gpu: 'webgl2', args: '', query: '', secs: 50, settle: 8, vsync: false, w: 1920, h: 1080, shot: '', out: '.', ...JSON.parse(process.argv[2]) };
const CARD = '0x150e'; // the Radeon 890M
if (!/hide_dri/.test(process.env.LD_PRELOAD ?? '')) throw new Error('start this through scripts/igpu-only/run.sh');

const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const server = http.createServer((q, r) => {
  const f = path.join(o.site, decodeURIComponent(new URL(q.url, 'http://x').pathname).replace(/\/$/, '/index.html'));
  fs.readFile(f, (e, b) => { r.writeHead(e ? 404 : 200, { 'content-type': types[path.extname(f)] ?? 'application/octet-stream' }); r.end(b); });
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const flags = ['--use-angle=vulkan', '--enable-features=Vulkan', '--ignore-gpu-blocklist', '--enable-gpu', '--enable-unsafe-webgpu',
  '--enable-webgpu-developer-features', '--mute-audio'];
if (!o.vsync) flags.push('--disable-gpu-vsync', '--disable-frame-rate-limit');
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM, args: flags });
const result = { load: Math.round(os.loadavg()[0]), gpu: o.gpu, name: o.name, query: o.query, errors: [] };
try {
  const page = await (await browser.newContext({ viewport: { width: o.w, height: o.h } })).newPage();
  await page.route(/youtube/, (r) => r.abort());
  page.on('console', (m) => {
    const t = m.text();
    if (/TRIAL/.test(t)) result.scene = t;
    else if ((m.type() === 'error' || m.type() === 'warning' || /panick|WARN|ERROR/.test(t)) && result.errors.length < 12) result.errors.push(t.slice(0, o.long ?? 300));
  });
  page.on('pageerror', (e) => /control flow/.test(e.message) || result.errors.push(e.message.slice(0, 300)));
  await page.addInitScript(([card, gpu, broken]) => {
    // Every adapter but the one card is refused, whoever asks.
    if (window.GPU) {
      const ask = GPU.prototype.requestAdapter;
      GPU.prototype.requestAdapter = async function (...a) {
        const adapter = await ask.apply(this, a);
        if (adapter && adapter.info.device !== card) throw new Error(`refused the adapter ${adapter.info.device} ${adapter.info.description}`);
        if (adapter) window.__adapter = `${adapter.info.device} ${adapter.info.description}, ${adapter.info.backend}`;
        return adapter;
      };
    }
    const t = window.__t = { gaps: [], busy: [], made: [], all: [], first: [], safari: 0 };
    let last = 0, spent = 0;
    const raf = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (f) => raf((at) => { const s = performance.now(); try { f(at); } finally { spent += performance.now() - s; } });
    // Its own callback comes first in each frame, so `spent` is all of the frame before.
    const tick = (at) => { if (last) { t.gaps.push(at - last); t.all.push([at, at - last]); t.busy.push(spent); } spent = 0; last = at; raf(tick); };
    raf(tick);
    const count = (proto, name) => {
      const was = proto?.[name];
      if (was) proto[name] = function (...a) { const s = performance.now(); const r = was.apply(this, a); t.first.push(s); t.made.push([Math.round(s), +(performance.now() - s).toFixed(1)]); return r; };
    };
    if (gpu === 'webgpu') ['createRenderPipeline', 'createComputePipeline'].forEach((n) => count(window.GPUDevice?.prototype, n));
    else count(WebGL2RenderingContext.prototype, 'linkProgram');
    // Shaders that give a texture or a sampler a name with `let`, which Safari refuses (bevyengine/bevy#26378).
    if (window.GPUDevice) {
      const shader = GPUDevice.prototype.createShaderModule;
      GPUDevice.prototype.createShaderModule = function (d) { if (/\blet \w*(texture|sampler_?) = \w+;/.test(d.code ?? '')) t.safari++; t.shaders = (t.shaders ?? 0) + 1; return shader.call(this, d); };
    }
    window.__draws = 0;
    const draws = gpu === 'webgpu' ? [window.GPURenderPassEncoder?.prototype, ['draw', 'drawIndexed', 'drawIndirect', 'drawIndexedIndirect']]
      : [WebGL2RenderingContext.prototype, ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced']];
    for (const n of draws[1]) { const was = draws[0]?.[n]; if (was) draws[0][n] = function (...a) { window.__draws++; return was.apply(this, a); }; }
    if (window.GPUAdapter) {
      const device = GPUAdapter.prototype.requestDevice;
      GPUAdapter.prototype.requestDevice = async function (...a) {
        if (broken === 'nodevice') throw new DOMException('the trial refuses a device', 'OperationError');
        return window.__device = await device.apply(this, a);
      };
    }
  }, [CARD, o.gpu, o.break]);
  await page.goto(`http://127.0.0.1:${server.address().port}/?args=${encodeURIComponent(o.args)}${o.query}`);
  // The browser must be on the card for WebGL and WebGPU alike before the game may start.
  const offered = await page.evaluate(async () => {
    const g = document.createElement('canvas').getContext('webgl2'), e = g?.getExtension('WEBGL_debug_renderer_info');
    const infos = [];
    for (const powerPreference of [undefined, 'low-power', 'high-performance']) infos.push((await navigator.gpu?.requestAdapter({ powerPreference }))?.info.device ?? 'none');
    return { webgl: e ? g.getParameter(e.UNMASKED_RENDERER_WEBGL) : 'none', webgpu: infos };
  });
  result.offered = offered;
  if (!/890M/.test(offered.webgl) || /VEGA20|MI50/i.test(offered.webgl)) throw new Error(`refused the WebGL renderer ${offered.webgl}`);
  if (offered.webgpu.some((d) => d !== CARD)) throw new Error(`refused the WebGPU adapters ${offered.webgpu}`);
  await page.waitForFunction(() => !document.getElementById('play').disabled || document.getElementById('play').hidden, null, { timeout: 120000 });
  if (await page.evaluate(() => document.getElementById('play').hidden)) throw new Error(await page.evaluate(() => document.getElementById('said').textContent + ' ' + document.getElementById('detail').textContent));
  result.click = await page.evaluate(() => Math.round(window.__click = performance.now()));
  await page.click('#play');
  await page.waitForFunction(() => document.getElementById('cover').style.display === 'none', null, { timeout: 180000 });
  const smooth = () => page.waitForFunction(() => { const g = window.__t.gaps; return g.length > 30 && g.slice(-20).every((d) => d < 250); }, null, { timeout: o.break ? 15000 : 180000 });
  // Started: the page's cover is gone, shaders are made, and twenty frames in a row came without a stop.
  result.cover = await page.evaluate(() => Math.round(performance.now() - window.__click));
  await smooth();
  result.smooth = await page.evaluate(() => Math.round(performance.now() - window.__click));
  result.adapter = await page.evaluate(() => window.__adapter);
  result.start = await page.evaluate(() => { const m = window.__t.made; return { pipelines: m.length, ms: Math.round(m.reduce((a, b) => a + b[1], 0)) }; });
  await page.waitForTimeout(o.settle * 1000);
  if (o.break === 'lose') {
    await page.evaluate(() => window.__device.destroy());
    await page.waitForTimeout(5000);
    result.after = await page.evaluate(() => ({ frames: window.__t.gaps.slice(-3), cover: document.getElementById('cover').style.display, said: document.getElementById('said').textContent }));
  }
  if (o.shot) await page.screenshot({ path: path.join(o.out, `${o.shot}.png`), timeout: 90000 });
  if (o.secs) {
    await page.evaluate(() => { Object.assign(window.__t, { gaps: [], busy: [], made: [] }); window.__draws = 0; });
    await page.waitForTimeout(o.secs * 1000);
    const t = await page.evaluate(() => ({ ...window.__t, draws: window.__draws, mem: performance.memory?.usedJSHeapSize }));
    const at = (l, q) => +[...l].sort((a, b) => a - b)[Math.floor((l.length - 1) * q)].toFixed(1);
    result.frames = t.gaps.length;
    result.frame = { fastest: at(t.gaps, 0.05), median: at(t.gaps, 0.5), p95: at(t.gaps, 0.95), longest: at(t.gaps, 1) };
    result.main = { fastest: at(t.busy, 0.05), median: at(t.busy, 0.5), p95: at(t.busy, 0.95), longest: at(t.busy, 1) };
    result.draws = Math.round(t.draws / t.gaps.length);
    result.made = t.made.map((m) => m[1]);
    if (o.series) fs.writeFileSync(path.join(o.out, `${o.series}.json`), JSON.stringify(t));
  }
  // Each time something was drawn that needed new pipelines, from 2 s after the first smooth frame on: when, how many, and the longest frame of the next 1.5 s.
  result.first = await page.evaluate((from) => {
    const t = window.__t, out = [];
    for (const at of t.first.filter((x) => x > from + 2000)) {
      if (out.length && at - out.at(-1)[0] < 1500) { out.at(-1)[1]++; continue; }
      out.push([Math.round(at), 1, Math.round(Math.max(...t.all.filter(([x]) => x > at - 50 && x < at + 1500).map(([, d]) => d)))]);
    }
    return out;
  }, result.smooth + result.click);
  result.longest = await page.evaluate((from) => window.__t.all.filter(([x]) => x > from).map(([, d]) => Math.round(d)).sort((a, b) => b - a).slice(0, 5), result.smooth + result.click);
  result.shaders = await page.evaluate(() => [window.__t.shaders, window.__t.safari]);
  result.canvas = await page.evaluate(() => { const c = document.getElementById('game'); return `${c.width}x${c.height}`; });
  if (await page.evaluate(() => document.getElementById('cover').style.display !== 'none')) result.errors.push('the page shows: ' + await page.evaluate(() => document.getElementById('said').textContent + document.getElementById('detail').textContent));
} catch (e) {
  result.failed = e.message.split('\n')[0];
  const page = browser.contexts()[0]?.pages()[0];
  result.page = await page?.evaluate(() => ({ cover: document.getElementById('cover').style.display, said: document.getElementById('said').textContent, detail: document.getElementById('detail').textContent.slice(0, 200) })).catch(() => 'no page');
}
console.log(JSON.stringify(result));
await browser.close(); server.close();
process.exit(result.failed ? 1 : 0);
