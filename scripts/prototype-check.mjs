#!/usr/bin/env node
// 校验 .open-design/redesign/ 原型套件：片段元数据 → 生成视图 → 索引链接 → 截图覆盖。
// 用法：node scripts/prototype-check.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const RD = path.join(ROOT, '.open-design/redesign');
const SRC = path.join(RD, 'src/views');
const VIEWS = path.join(RD, 'views');
const SHOTS = path.join(RD, 'shots');

// 契约 §5：必须存在的视图（group/id）。可选视图未列在此。
const REQUIRED = {
  panel: ['network', 'network-process', 'billing', 'billing-expanded', 'billing-merged', 'billing-empty', 'token', 'system'],
  system: ['cpu', 'gpu', 'memory', 'disk', 'pressure', 'sensors', 'process-tree', 'history-export'],
  billing: ['instances', 'credential-dialog', 'usage-chart', 'detail-quota-claude', 'detail-quota-codex', 'detail-quota-cursor', 'detail-balance-deepseek', 'detail-balance-moonshot', 'detail-key-openrouter', 'detail-error-open-design'],
  token: ['detail-cache', 'detail-bucket', 'detail-hourly', 'detail-trend', 'distro'],
  clipboard: ['popup-default', 'popup-search', 'popup-favorites', 'popup-filters', 'popup-preview', 'popup-actions', 'popup-stack', 'popup-snippets', 'popup-organize', 'popup-trash', 'popup-confirm', 'popup-import', 'popup-lock', 'popup-empty', 'popup-spec'],
  snip: ['overlay-select', 'overlay-window', 'overlay-annotate', 'overlay-hints', 'overlay-options', 'overlay-text', 'overlay-ocr-flow', 'ocr-panel', 'overlay-scroll', 'overlay-multi', 'overlay-delay', 'overlay-quick', 'overlay-pin-edit', 'pin-window', 'pin-menu', 'history-gallery', 'pin-manager', 'snip-spec'],
  global: ['shortcuts-sheet', 'onboarding'],
};

const problems = [];
const warnings = [];
const found = [];

function walk(dir) {
  if (!fs.existsSync(dir)) return [];
  const out = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) out.push(...walk(p));
    else if (e.name.endsWith('.html')) out.push(p);
  }
  return out;
}

const indexHtml = fs.existsSync(path.join(RD, 'index.html')) ? fs.readFileSync(path.join(RD, 'index.html'), 'utf8') : '';
if (!indexHtml) problems.push('缺 index.html（先跑 node .open-design/redesign/build.mjs）');

for (const file of walk(SRC)) {
  const rel = path.relative(RD, file);
  const first = fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '').split(/\r?\n/, 1)[0].trim();
  const m = /^<!--\s*view\s+(\{[\s\S]*\})\s*-->$/.exec(first);
  if (!m) { problems.push(rel + ':1 首行不是 <!-- view {...} -->'); continue; }
  let meta;
  try { meta = JSON.parse(m[1]); } catch (e) { problems.push(rel + ':1 JSON 解析失败 ' + e.message); continue; }
  const group = meta.group || path.basename(path.dirname(file));
  const id = meta.id || path.basename(file, '.html').replace(/^\d+[-_]/, '');
  const name = group + '--' + id + '.html';
  found.push({ group, id, name, src: rel, meta });
  const out = path.join(VIEWS, name);
  if (!fs.existsSync(out)) { problems.push(rel + ' 缺生成视图 views/' + name + '（重跑 build.mjs）'); continue; }
  const html = fs.readFileSync(out, 'utf8');
  if (/<script[^>]+\ssrc=/i.test(html) || /<link[^>]+rel=["']?stylesheet/i.test(html)) problems.push('views/' + name + ' 非自包含（外链样式/脚本）');
  if (/<img[^>]+\ssrc=["']https?:/i.test(html) || /url\(["']?https?:/i.test(html)) problems.push('views/' + name + ' 含外链图片/资源');
  if (/lorem ipsum/i.test(html)) problems.push('views/' + name + ' 含 lorem ipsum 占位文案');
  // 注意：剪贴板片段的 {{date}}/{{time}} 等是产品内的真实模板占位符文案，不做模板残留检查。
  const esc = name.replace(/\.html$/, '');
  if (indexHtml && !indexHtml.includes(name)) problems.push('index.html 未链接 views/' + name);
  const shots = fs.existsSync(SHOTS) ? fs.readdirSync(SHOTS) : [];
  const hasShot = shots.some((s) => s.startsWith(esc + '-') && /\.(jpg|jpeg|png)$/i.test(s));
  if (!hasShot) warnings.push('views/' + name + ' 无截图（期望 shots/' + esc + '-light.jpg）');
}

for (const [group, ids] of Object.entries(REQUIRED)) {
  for (const id of ids) {
    if (!found.some((v) => v.group === group && v.id === id)) problems.push('缺必需视图 ' + group + '/' + id + '（src/views/' + group + '/' + id + '.html）');
  }
}

const byGroup = {};
for (const v of found) { byGroup[v.group] = (byGroup[v.group] || 0) + 1; }
const generated = fs.existsSync(VIEWS) ? fs.readdirSync(VIEWS).filter((f) => f.endsWith('.html')).length : 0;
console.log('原型套件检查：片段 ' + found.length + ' 个，生成视图 ' + generated + ' 个，分组 ' + JSON.stringify(byGroup));
for (const w of warnings) console.log('  WARN  ' + w);
for (const p of problems) console.log('  FAIL  ' + p);
if (problems.length) { console.log('结果：FAIL（' + problems.length + ' 个问题）'); process.exit(1); }
console.log('结果：OK' + (warnings.length ? '（' + warnings.length + ' 条警告）' : ''));
