#!/usr/bin/env node
// leader 统一口径验收：对 .open-design/redesign/views/*.html 逐视图按画布尺寸截图 + 量测。
// 用法：node scripts/prototype-accept.mjs [--only group] [--out dir]
// 只关自己的 agent-browser 会话 rd-lead-accept。
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const RD = path.join(ROOT, '.open-design/redesign');
const SRC = path.join(RD, 'src/views');
const OUT = path.join(RD, 'accept');
const SHOTS = path.join(OUT, 'shots');
const SESSION = 'rd-lead-accept';
const args = process.argv.slice(2);
const only = args.includes('--only') ? args[args.indexOf('--only') + 1] : null;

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
  if (!m) { console.error('bad meta: ' + file); process.exit(1); }
  const meta = JSON.parse(m[1]);
  const group = meta.group || path.basename(path.dirname(file));
  const id = meta.id || path.basename(file, '.html').replace(/^\d+[-_]/, '');
  if (only && group !== only) continue;
  const canvas = (meta.canvas || (meta.kind === 'free' ? '1280x800' : '432x560')).split(/[xX×]/).map(Number);
  views.push({ group, id, kind: meta.kind || 'panel', w: canvas[0], h: canvas[1], file: group + '--' + id + '.html' });
}

const ab = (a) => execFileSync('agent-browser', ['--session', SESSION, ...a], { encoding: 'utf8', timeout: 60000, stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const MEASURE = `(() => {
  const de = document.documentElement;
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  const clickables = [...document.querySelectorAll('button,a[href],input,select,textarea,[role=tab],[role=button]')].filter(vis);
  const smallClick = clickables.filter((e) => { const r = e.getBoundingClientRect(); return r.height < 27.5 || r.width < 27.5; })
    .slice(0, 12).map((e) => ({ t: (e.textContent || e.getAttribute('aria-label') || e.className || '').trim().slice(0, 24), w: Math.round(e.getBoundingClientRect().width), h: Math.round(e.getBoundingClientRect().height) }));
  const leaves = [...document.querySelectorAll('body *')].filter((e) => e.childElementCount === 0 && vis(e) && e.textContent.trim());
  const fonts = leaves.map((e) => parseFloat(getComputedStyle(e).fontSize)).filter((n) => n > 0);
  const win = document.querySelector('.rd-win') || document.querySelector('.rd-free');
  const wr = win ? win.getBoundingClientRect() : null;
  const content = document.querySelector('.rd-content');
  const over = [...document.querySelectorAll('.rd-win *, .rd-free *')].filter((e) => { const r = e.getBoundingClientRect(); const p = e.closest('.rd-content,.rd-free,.rd-win'); if (!p) return false; const pr = p.getBoundingClientRect(); return r.right > pr.right + 1 || r.left < pr.left - 1; }).slice(0, 8).map((e) => (typeof e.className === 'string' ? e.className : e.tagName).slice(0, 40));
  return JSON.stringify({ sw: de.scrollWidth, cw: de.clientWidth, sh: de.scrollHeight, ch: de.clientHeight,
    win: wr ? { w: Math.round(wr.width), h: Math.round(wr.height) } : null,
    content: content ? { ch: content.clientHeight, sh: content.scrollHeight } : null,
    minFont: fonts.length ? Math.min(...fonts) : null, smallClick, over, errors: (window.__rdErrors || []).length });
})()`;

const results = [];
for (const v of views) {
  const file = path.join(RD, 'views', v.file);
  if (!fs.existsSync(file)) { console.log('MISSING ' + v.file); continue; }
  const vw = v.kind === 'free' ? Math.max(v.w + 80, 1440) : v.w;
  const vh = v.kind === 'free' ? Math.max(v.h + 100, 900) : v.h;
  const url = 'file://' + file + '?theme=light';
  try {
    ab(['open', url]);
    ab(['set', 'viewport', String(vw), String(vh)]);
    ab(['wait', '250']);
    const shot = path.join(SHOTS, v.group + '--' + v.id + '.jpg');
    ab(['screenshot', '--screenshot-format', 'jpeg', '--screenshot-quality', '80', shot]);
    const raw = ab(['eval', MEASURE]);
    let parsed; try { parsed = JSON.parse(JSON.parse(raw)); } catch { try { parsed = JSON.parse(raw); } catch { parsed = { raw: raw.slice(0, 200) }; } }
    const row = { view: v.group + '/' + v.id, ...parsed };
    results.push(row);
    console.log(v.group + '/' + v.id + ' ' + JSON.stringify({ win: row.win, minFont: row.minFont, small: row.smallClick?.length ?? '?', over: row.over?.length ?? '?', content: row.content }));
  } catch (e) {
    results.push({ view: v.group + '/' + v.id, error: String(e.message || e).slice(0, 300) });
    console.log('ERROR ' + v.group + '/' + v.id + ': ' + String(e.message || e).slice(0, 200));
  }
}

fs.writeFileSync(path.join(OUT, 'metrics.json'), JSON.stringify(results, null, 2));
console.log('views=' + results.length + ' errors=' + results.filter((r) => r.error).length + ' metrics=' + path.join(OUT, 'metrics.json'));
try { ab(['close']); } catch {}
if (results.some((r) => r.error)) process.exit(1);
