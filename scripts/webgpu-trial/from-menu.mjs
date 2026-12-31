// Starts a skirmish the way a player does, through the menu and its loading page, runs it at 8x until the
// computer attacks, and lists what was compiled in the match and the longest frame after each.
// scripts/igpu-only/run.sh node scripts/webgpu-trial/from-menu.mjs '{"gpu":"webgl2","site":...,"secs":60,"out":...}'
import { createRequire } from 'node:module'; import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
const { chromium } = createRequire(`${process.env.PLAYWRIGHT}/`)('playwright-core');
const o = { gpu: 'webgl2', secs: 60, out: '.', ...JSON.parse(process.argv[2]) };
if (!/hide_dri/.test(process.env.LD_PRELOAD ?? '')) throw new Error('start this through scripts/igpu-only/run.sh');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const server = http.createServer((q, r) => { const f = path.join(o.site, decodeURIComponent(new URL(q.url, 'http://x').pathname).replace(/\/$/, '/index.html'));
  fs.readFile(f, (e, b) => { r.writeHead(e ? 404 : 200, { 'content-type': types[path.extname(f)] ?? 'application/octet-stream' }); r.end(b); }); }).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM, args: ['--use-angle=vulkan', '--enable-features=Vulkan', '--ignore-gpu-blocklist', '--enable-gpu', '--enable-unsafe-webgpu', '--enable-webgpu-developer-features', '--mute-audio'] });
try {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
  await page.route(/youtube/, (r) => r.abort());
  await page.addInitScript(() => {
    const ask = window.GPU?.prototype.requestAdapter;
    if (ask) GPU.prototype.requestAdapter = async function (...a) { const x = await ask.apply(this, a); if (x && x.info.device !== '0x150e') throw new Error('refused ' + x.info.device); return x; };
    window.__made = []; window.__all = []; let last = 0;
    const tick = (at) => { if (last) window.__all.push([at, at - last]); last = at; requestAnimationFrame(tick); }; requestAnimationFrame(tick);
    const src = new WeakMap(), of = new WeakMap(), G = WebGL2RenderingContext.prototype;
    const wrap = (p, n, f) => { const was = p?.[n]; if (was) p[n] = function (...a) { f.call(this, a); return was.apply(this, a); }; };
    wrap(G, 'shaderSource', ([s, t]) => src.set(s, t));
    wrap(G, 'attachShader', ([p, s]) => of.set(p, [...(of.get(p) ?? []), src.get(s)]));
    wrap(G, 'linkProgram', ([p]) => window.__made.push([performance.now(), (of.get(p) ?? []).join('\n//----\n')]));
    wrap(window.GPUDevice?.prototype, 'createRenderPipeline', ([d]) => window.__made.push([performance.now(), `${d.label} ${d.fragment?.targets?.[0]?.blend ? 'blend' : ''}`]));
    addEventListener('DOMContentLoaded', () => new MutationObserver(() => { if (document.getElementById('wait').classList.contains('up')) window.__up ??= performance.now(); else if (window.__up) window.__shown ??= performance.now(); }).observe(document.getElementById('wait'), { attributes: true }));
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  const gl = await page.evaluate(() => { const g = document.createElement('canvas').getContext('webgl2'); return g.getParameter(g.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL); });
  if (!/890M/.test(gl)) throw new Error('refused ' + gl);
  await page.waitForFunction(() => !document.getElementById('play').disabled, null, { timeout: 60000 });
  await page.click('#play');
  await page.waitForFunction(() => document.getElementById('cover').style.display === 'none', null, { timeout: 120000 });
  await page.waitForTimeout(4000);
  for (let k = 0; ; k++) {
    await page.mouse.click(284, 351, { delay: 400 }); await page.waitForTimeout(1500); await page.mouse.click(1119, 671, { delay: 400 });
    if (await page.waitForFunction(() => window.__up, null, { timeout: 6000 }).then(() => 1, () => 0)) break;
    await page.screenshot({ path: `${o.out}/menu-${o.gpu}-stuck.png` }); if (k > 1) throw new Error('no match');
  }
  await page.waitForFunction(() => window.__shown, null, { timeout: 60000 });
  await page.waitForTimeout(1000); await page.mouse.click(195, 26, { delay: 200 });
  await page.waitForTimeout(o.secs * 1000);
  await page.screenshot({ path: `${o.out}/menu-${o.gpu}.png` });
  const r = await page.evaluate(() => ({ up: window.__up, shown: window.__shown, before: window.__made.filter(([t]) => t < window.__up).length, behind: window.__made.filter(([t]) => t >= window.__up && t < window.__shown).length,
    after: window.__made.filter(([t]) => t >= window.__shown).map(([t, s]) => [Math.round(t - window.__shown), Math.round(Math.max(...window.__all.filter(([x]) => x > t - 50 && x < t + 1500).map(([, d]) => d))), s]) }));
  r.after.forEach(([, , s], i) => fs.writeFileSync(`${o.out}/late-${o.gpu}-${i}.txt`, s));
  console.log(o.gpu, `loading page ${Math.round(r.shown - r.up)} ms; compiled before it ${r.before}, behind it ${r.behind}, in the match:`, JSON.stringify(r.after.map(([t, d, s]) => [t, d, s.length < 90 ? s : s.length])));
} finally { await browser.close(); server.close(); }
