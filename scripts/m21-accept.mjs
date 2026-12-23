#!/usr/bin/env node
// M21 生产实现验收：按 docs/46 路由映射对生产 URL 逐视图截图（浅/深）+ 量测。
// 用法：node scripts/m21-accept.mjs --base http://127.0.0.1:1420 [--only panel--token,system--cpu] [--themes light,dark]
// 只关自己的 agent-browser 会话 m21-lead-accept。截图与量测默认落 .open-design/redesign/accept-m21/（本地留档，不入库）。
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const RD = path.join(ROOT, '.open-design/redesign');
const SRC = path.join(RD, 'src/views');
const args = process.argv.slice(2);
const arg = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const BASE = arg('--base', 'http://127.0.0.1:1420');
const OUT = arg('--out', path.join(RD, 'accept-m21'));
const SHOTS = path.join(OUT, 'shots');
const ONLY = arg('--only', '').split(',').filter(Boolean);
const THEMES = arg('--themes', 'light,dark').split(',').filter(Boolean);
const SESSION = 'm21-lead-accept';
fs.mkdirSync(SHOTS, { recursive: true });

function walk(dir) {
  const out = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) out.push(...walk(p));
    else if (e.name.endsWith('.html')) out.push(p);
  }
  return out;
}

const views = [];
for (const file of walk(SRC).sort()) {
  const first = fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '').split(/\r?\n/, 1)[0].trim();
  const m = /^<!--\s*view\s+(\{[\s\S]*\})\s*-->$/.exec(first);
  if (!m) continue;
  const meta = JSON.parse(m[1]);
  const group = meta.group || path.basename(path.dirname(file));
  const id = meta.id || path.basename(file, '.html').replace(/^\d+[-_]/, '');
  if (group === 'sample') continue;
  const view = group + '--' + id;
  if (ONLY.length && !ONLY.some((o) => o === view || o === group)) continue;
  views.push({ group, id, view });
}

// docs/46 §2 映射：原型视图 → 生产 URL 查询串。无法映射的给 null 并报 SKIP。
function routeFor(group, id) {
  if (group === 'panel') {
    if (id === 'network') return '?tab=network';
    if (id === 'network-process') return '?tab=network&detail=network-process';
    if (id === 'billing') return '?tab=billing';
    if (id === 'billing-expanded') return '?tab=billing&detail=ollama';
    if (id === 'billing-merged') return '?tab=billing&detail=merged';
    if (id === 'billing-empty') return '?tab=billing&detail=empty';
    if (id === 'token') return '?tab=token';
    if (id === 'system') return '?tab=system';
    return null;
  }
  if (group === 'system') return '?tab=system&detail=' + encodeURIComponent(id);
  if (group === 'billing') {
    if (id === 'credential-dialog') return '?tab=billing&detail=credential';
    if (id.startsWith('detail-')) return '?tab=billing&detail=' + encodeURIComponent(id.slice('detail-'.length));
    return '?tab=billing&detail=' + encodeURIComponent(id);
  }
  if (group === 'token') {
    if (id.startsWith('detail-')) return '?tab=token&detail=' + encodeURIComponent(id.slice('detail-'.length));
    if (id === 'distro') return '?tab=token&detail=distro';
    return null;
  }
  if (group === 'global' && id === 'shortcuts-sheet') return '?tab=token&shortcuts=1';
  if (group === 'clipboard') {
    if (id === 'popup-spec') return null;
    const map = {
      'popup-search': '?window=clipboard-popup&clipview=popup-search&clipq=ui',
      'popup-lock': '?window=clipboard-popup&clip=locked&clipview=popup-lock',
      'popup-empty': '?window=clipboard-popup&clip=empty&clipview=popup-empty',
    };
    return map[id] || ('?window=clipboard-popup&clipview=' + id);
  }
  if (group === 'snip') {
    if (id === 'snip-spec') return null;
    const demo = '?overlay=demo&display=0&scale=1&demo=';
    const map = {
      'overlay-select': demo + 'select', 'overlay-window': demo + 'window', 'overlay-annotate': demo + 'annotate',
      'overlay-options': demo + 'options', 'overlay-text': demo + 'text', 'overlay-ocr-flow': demo + 'ocr-flow',
      'ocr-panel': demo + 'ocr-panel', 'overlay-scroll': demo + 'scroll', 'overlay-multi': demo + 'multi',
      'overlay-delay': demo + 'delay&countdown=3000', 'overlay-quick': demo + 'quick',
      'overlay-pin-edit': demo + 'pin-edit&pinEdit=1', 'pin-window': demo + 'pin-window', 'pin-menu': demo + 'pin-menu',
      'history-gallery': '?overlay=history-gallery&display=0&scale=1&demo=history-gallery',
      'pin-manager': '?overlay=pin-manager&display=0&scale=1&demo=pin-manager',
    };
    return map[id] || null;
  }
  return null;
}

const ab = (a) => execFileSync('agent-browser', ['--session', SESSION, ...a], { encoding: 'utf8', timeout: 60000, stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const parseEval = (s) => { const v = JSON.parse(s); return typeof v === 'string' ? JSON.parse(v) : v; };
const MEASURE = `(() => {
  const de = document.documentElement;
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  const click = [...document.querySelectorAll('button,a[href],input,select,textarea,[role=tab],[role=button],[role=switch]')].filter(vis);
  const smallAll = click.filter((e) => { const r = e.getBoundingClientRect(); return r.height < 27.5 || r.width < 27.5; });
  const smallTotal = smallAll.length;
  const small = smallAll.slice(0, 12).map((e) => ({ t: (e.textContent || e.getAttribute('aria-label') || e.className || '').trim().slice(0, 24), w: Math.round(e.getBoundingClientRect().width), h: Math.round(e.getBoundingClientRect().height) }));
  const leaves = [...document.querySelectorAll('body *')].filter((e) => e.childElementCount === 0 && vis(e) && e.textContent.trim());
  const fonts = leaves.map((e) => parseFloat(getComputedStyle(e).fontSize)).filter((n) => n > 0);
  const panel = document.querySelector('.rd-win, .panel, .clip-win'); const pr = panel ? panel.getBoundingClientRect() : null;
  const content = document.querySelector('.rd-content, .content');
  return JSON.stringify({ sw: de.scrollWidth, cw: de.clientWidth, sh: de.scrollHeight, ch: de.clientHeight, panel: pr ? { w: Math.round(pr.width), h: Math.round(pr.height) } : null, content: content ? { ch: content.clientHeight, sh: content.scrollHeight } : null, minFont: fonts.length ? Math.min(...fonts) : null, smallClick: small, smallTotal, clickCount: click.length });
})()`;

const metrics = [];
let failed = 0;
try {
  for (const v of views) {
    const route = routeFor(v.group, v.id);
    if (!route) { metrics.push({ view: v.view, skipped: '无生产路由（演示规格页或 snip 待接入）' }); console.log('SKIP ' + v.view); continue; }
    const free = v.group === 'clipboard' || v.group === 'snip';
    ab(['set', 'viewport', free ? '1280' : '432', free ? '800' : '560']);
    const url = BASE + '/' + route;
    ab(['open', url]);
    ab(['wait', '1300']);
    const rec = { view: v.view, url, themes: {} };
    for (const theme of THEMES) {
      ab(['eval', 'document.documentElement.setAttribute("data-theme","' + theme + '")']);
      ab(['wait', '250']);
      const shot = path.join(SHOTS, v.view + '-' + theme + '.png');
      ab(['screenshot', shot]);
      const m = parseEval(ab(['eval', MEASURE]));
      let errCount = 0;
      try { const e = JSON.parse(ab(['errors', '--json'])); errCount = e?.data?.errors?.length ?? 0; } catch {}
      rec.themes[theme] = { ...m, errors: errCount };
      if (errCount > 0 || (m.minFont !== null && m.minFont < 11)) failed++;
    }
    metrics.push(rec);
    const l = rec.themes.light || rec.themes[Object.keys(rec.themes)[0]];
    console.log(v.view + ' minFont=' + l.minFont + ' smallClick=' + l.smallTotal + ' errors=' + l.errors + ' panel=' + JSON.stringify(l.panel));
  }
} finally {
  try { ab(['close', '--all']); } catch {}
}
fs.writeFileSync(path.join(OUT, 'metrics.json'), JSON.stringify(metrics, null, 2));
console.log('wrote ' + path.join(OUT, 'metrics.json') + ' views=' + metrics.length + ' failed=' + failed);
process.exit(failed ? 1 : 0);
