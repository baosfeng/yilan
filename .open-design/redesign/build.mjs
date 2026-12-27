#!/usr/bin/env node
// 一览 · 重设计原型套件构建器（零依赖，node >= 18）
// 用法：node .open-design/redesign/build.mjs
// 输入：src/views/<group>/*.html（首行 <!-- view {...} -->）+ src/tokens.css + src/shell.css + src/shell.js + src/domains/*.css
// 输出：views/<group>--<id>.html（单文件自包含）+ index.html
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const SRC = path.join(ROOT, 'src');
const VIEWS_SRC = path.join(SRC, 'views');
const DOMAINS_SRC = path.join(SRC, 'domains');
const OUT_VIEWS = path.join(ROOT, 'views');

const readText = (p) => fs.readFileSync(p, 'utf8');
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const rel = (p) => path.relative(ROOT, p);

// ---------- 静态配置 ----------
const TABS = [
  ['network', '网络', '⌘1'],
  ['billing', '额度', '⌘2'],
  ['token', 'Token', '⌘3'],
  ['system', '系统', '⌘4'],
];
const TAB_KEYS = ['network', 'billing', 'token', 'system', 'clipboard', 'snip', 'none'];
const TAB_ICONS = {
  network: '<path d="M1.6 8h2.9l1.7-4 3 8 1.7-4h3.5"/>',
  billing: '<path d="M2.4 11.6a5.8 5.8 0 1 1 11.2 0"/><path d="M8 11.4l2.7-3.3"/><circle cx="8" cy="11.5" r=".6" fill="currentColor" stroke="none"/>',
  token: '<path d="M3 3 8 8l5-5"/><path d="M8 8v5"/>',
  system: '<rect x="1.8" y="2.6" width="12.4" height="8.4" rx="1.8"/><path d="M5.2 13.4h5.6M8 11v2.4"/>',
};
const tabSvg = (id) => '<svg class="ic" viewBox="0 0 16 16" aria-hidden="true">' + TAB_ICONS[id] + '</svg>';

const GROUP_ORDER = ['panel', 'system', 'billing', 'token', 'clipboard', 'snip', 'global', 'sample'];
const GROUP_META = {
  panel: { zh: '主面板', desc: '主屏页：网络 / 额度 / Token / 系统' },
  system: { zh: '系统详情', desc: 'CPU / GPU / 内存 / 磁盘 / 压力 / 传感器 / 进程树 / 历史导出' },
  billing: { zh: '额度二级与详情', desc: '卡片详情（配额/余额/Key/错误/用量）/ 实例管理 / 凭据弹层 / 用量趋势' },
  token: { zh: 'Token 详情', desc: '缓存 / 分桶 / 小时 / 趋势 / 分布' },
  clipboard: { zh: '剪贴板弹出条', desc: '屏幕底部弹出条：默认/搜索/收藏/筛选/预览/动作/多选/片段/整理/回收站/锁定/空态/规格' },
  snip: { zh: '截图浮层', desc: '屏幕级截图：框选/窗口吸附/标注/工具条选项/OCR/长截图/多选拼合/延时/快速动作/贴图/历史/贴图管理/规格' },
  global: { zh: '全局浮层', desc: '快捷键速查等面板内模态' },
  sample: { zh: '壳示例', desc: '底座自测片段（仅用于验证外壳）' },
};

const THEME_HEAD_JS = 'try{var q=new URLSearchParams(location.search).get("theme");if(q==="dark"||q==="light")document.documentElement.setAttribute("data-theme",q);}catch(e){}';

// ---------- 元数据解析 ----------
const errors = [];
const fail = (file, msg) => errors.push(rel(file) + ':1: ' + msg);

function parseMeta(file, raw, dir, fname) {
  const text = raw.replace(/^\uFEFF/, '');
  const first = text.split(/\r?\n/, 1)[0];
  const trimmed = first.trim();
  const m = /^<!--\s*view\s+(\{[\s\S]*\})\s*-->$/.exec(trimmed);
  if (!m) {
    fail(file, '第 1 行必须为 <!-- view {...} --> JSON 注释；实际首行：' + (trimmed ? trimmed.slice(0, 100) : '（空行）'));
    return null;
  }
  let j;
  try { j = JSON.parse(m[1]); } catch (e) {
    fail(file, '首行 view 注释 JSON 解析失败：' + e.message);
    return null;
  }
  if (!j || typeof j !== 'object' || Array.isArray(j)) { fail(file, 'view 元数据必须是 JSON 对象'); return null; }

  const group = j.group === undefined ? dir : j.group;
  if (group !== dir) { fail(file, 'group="' + group + '" 与所在目录 "' + dir + '" 不一致'); return null; }

  let id = j.id;
  if (id === undefined || id === null || id === '') {
    const stem = fname.replace(/\.html$/i, '');
    const mm = /^\d+[-_](.+)$/.exec(stem);
    id = mm ? mm[1] : stem;
  }
  if (typeof id !== 'string' || !/^[a-z0-9][a-z0-9_-]*$/.test(id)) {
    fail(file, 'id 必须匹配 [a-z0-9][a-z0-9_-]*（实际：' + JSON.stringify(id) + '）'); return null;
  }
  if (typeof j.title !== 'string' || !j.title.trim()) { fail(file, 'title 必须为非空字符串'); return null; }

  const kind = j.kind === undefined ? 'panel' : j.kind;
  if (kind !== 'panel' && kind !== 'free') { fail(file, 'kind 只能是 "panel" 或 "free"（实际：' + JSON.stringify(kind) + '）'); return null; }

  let tab = j.tab === undefined ? (TAB_KEYS.includes(dir) && dir !== 'panel' ? dir : 'none') : j.tab;
  if (!TAB_KEYS.includes(tab)) { fail(file, 'tab 必须是 ' + TAB_KEYS.join('|') + '（实际：' + JSON.stringify(tab) + '）'); return null; }

  const canvasRaw = j.canvas === undefined ? (kind === 'panel' ? '432x560' : '1280x800') : j.canvas;
  const cm = typeof canvasRaw === 'string' ? /^\s*(\d{2,5})\s*[xX×]\s*(\d{2,5})\s*$/.exec(canvasRaw) : null;
  if (!cm) { fail(file, 'canvas 必须是 "WxH" 形式（如 432x560 / 1280x800）；实际：' + JSON.stringify(canvasRaw)); return null; }
  const canvasW = Number(cm[1]), canvasH = Number(cm[2]);
  if (!canvasW || !canvasH) { fail(file, 'canvas 宽高必须为正数'); return null; }

  const flush = j.flush === undefined ? false : j.flush;
  if (typeof flush !== 'boolean') { fail(file, 'flush 必须是 true / false（实际：' + JSON.stringify(flush) + '）'); return null; }

  const domain = j.domain === undefined ? dir : j.domain;
  if (typeof domain !== 'string' || !/^[a-z0-9][a-z0-9_-]*$/.test(domain)) { fail(file, 'domain 必须匹配 [a-z0-9][a-z0-9_-]*（实际：' + JSON.stringify(domain) + '）'); return null; }

  const body = text.split(/\r?\n/).slice(1).join('\n').replace(/^\s*\n/, '');
  if (/^\s*$/.test(body)) { fail(file, '片段正文为空（只有 view 注释）'); return null; }
  if (/<html[\s>]/i.test(body) || /<!doctype/i.test(body)) { fail(file, '片段只写视图内容，不要包含 <!doctype>/<html>（外壳由 build.mjs 生成）'); return null; }

  return { group, id, title: j.title.trim(), kind, tab, canvas: canvasW + 'x' + canvasH, canvasW, canvasH, flush, domain, file: group + '--' + id + '.html', body };
}

// ---------- 扫描 ----------
const items = [];
const seenFiles = new Map();
if (fs.existsSync(VIEWS_SRC)) {
  const dirs = fs.readdirSync(VIEWS_SRC, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name).sort();
  for (const dir of dirs) {
    const gdir = path.join(VIEWS_SRC, dir);
    const files = fs.readdirSync(gdir, { withFileTypes: true }).filter((f) => f.isFile() && f.name.endsWith('.html')).map((f) => f.name).sort();
    for (const fname of files) {
      const file = path.join(gdir, fname);
      const meta = parseMeta(file, readText(file), dir, fname);
      if (!meta) continue;
      if (seenFiles.has(meta.file)) {
        errors.push(rel(file) + ':1: 输出文件名 ' + meta.file + ' 与 ' + seenFiles.get(meta.file) + ' 冲突（group+id 重复）');
        continue;
      }
      seenFiles.set(meta.file, rel(file));
      items.push({ ...meta, src: rel(file) });
    }
  }
}

if (errors.length) {
  console.error('构建失败：' + errors.length + ' 个片段解析错误');
  for (const e of errors) console.error('  ✗ ' + e);
  process.exit(1);
}

// ---------- 资源读取 ----------
const tokensCss = readText(path.join(SRC, 'tokens.css'));
const shellCss = readText(path.join(SRC, 'shell.css'));
const shellJs = readText(path.join(SRC, 'shell.js'));
const domainFiles = fs.existsSync(DOMAINS_SRC)
  ? fs.readdirSync(DOMAINS_SRC, { withFileTypes: true }).filter((f) => f.isFile() && f.name.endsWith('.css')).map((f) => f.name).sort()
  : [];
const domainCss = domainFiles.map((f) => '/* ---- domains/' + f + ' ---- */\n' + readText(path.join(DOMAINS_SRC, f))).join('\n');
const allCss = [tokensCss, shellCss, domainCss].join('\n');
if (allCss.includes('</style')) { console.error('构建失败：CSS 中包含 </style 字面量，会截断内联样式'); process.exit(1); }
if (shellJs.includes('</script')) { console.error('构建失败：src/shell.js 中包含 </script 字面量'); process.exit(1); }

// ---------- 外壳 ----------
const hasView = (group, id) => items.some((v) => v.group === group && v.id === id);
const hasShortcuts = hasView('global', 'shortcuts-sheet');

function renderTabs(active) {
  return TABS.map(([id, label, key]) => {
    const on = id === active;
    const inner = tabSvg(id) + '<span>' + label + '</span><span class="rd-tab-key" aria-hidden="true" data-od-id="shell-tab-key-' + id + '">' + key + '</span>';
    const hint = ' aria-label="' + label + '（' + key + '）" title="' + label + '（' + key + '）"';
    const link = hasView('panel', id);
    if (link) {
      return '<a class="rd-tab" role="tab" href="panel--' + id + '.html" data-rd-keep-theme aria-selected="' + on + '"' + (on ? ' aria-current="page"' : '') + hint + '>' + inner + '</a>';
    }
    return '<span class="rd-tab" role="tab" aria-disabled="true" aria-selected="' + on + '"' + hint + '>' + inner + '</span>';
  }).join('');
}

function renderDock() {
  return [
    '<div class="rd-dock" data-rd-chrome="demo-only" aria-label="原型辅助控件（非产品界面）">',
    '  <button type="button" class="rd-dock-btn" data-rd-theme-toggle aria-label="切换深浅色" title="切换深浅色">',
    '    <svg class="rd-ic-sun" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="2.6"/><path d="M8 1.8v1.4M8 12.8v1.4M1.8 8h1.4M12.8 8h1.4M3.6 3.6l1 1M11.4 11.4l1 1M12.4 3.6l-1 1M4.6 11.4l-1 1"/></svg>',
    '    <svg class="rd-ic-moon" viewBox="0 0 16 16" aria-hidden="true"><path d="M13.2 9.6A5.4 5.4 0 0 1 6.4 2.8a5.4 5.4 0 1 0 6.8 6.8z"/></svg>',
    '  </button>',
    '  <a class="rd-dock-btn rd-dock-home" href="../index.html" data-rd-keep-theme aria-label="返回总索引" title="返回总索引">≡</a>',
    '</div>',
  ].join('\n');
}

function renderBand() {
  const q = hasShortcuts
    ? '<a class="rd-q" href="global--shortcuts-sheet.html" data-rd-keep-theme aria-label="快捷键速查" title="快捷键速查（?）" aria-haspopup="dialog"><span class="rd-q-box">?</span></a>'
    : '<span class="rd-q" aria-disabled="true" aria-label="快捷键速查（未提供）" title="快捷键速查（未提供）"><span class="rd-q-box">?</span></span>';
  const gear = '<button type="button" class="rd-gear" data-rd-settings aria-label="设置（⌘,）" title="设置（⌘,）" data-od-id="shell-settings"><span class="rd-gear-box"><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v1.6M8 12.6v1.6M1.8 8h1.6M12.6 8h1.6M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M12.4 3.6l-1.1 1.1M4.7 11.3l-1.1 1.1"/></svg></span></button>';
  return [
    '<footer class="rd-band" aria-label="面板状态带">',
    '  <span class="rd-stat"><span>CPU <b>38%</b></span><span class="rd-meter" aria-hidden="true"><i style="width:38%"></i></span></span>',
    '  <span class="rd-stat"><span>内存 <b>82%</b></span><span class="rd-meter" aria-hidden="true"><i style="width:82%"></i></span></span>',
    '  <span class="rd-spring"></span>',
    '  <span class="rd-band-hint" data-od-id="shell-band-hint"><kbd>⌘R</kbd> 刷新 · <kbd>Esc</kbd> 收起</span>',
    '  ' + gear,
    '  ' + q,
    '</footer>',
  ].join('\n');
}

function renderBody(v) {
  if (v.kind === 'free') {
    return [
      '<div class="rd-stage" data-kind="free" data-view="' + esc(v.group + '/' + v.id) + '" data-canvas="' + v.canvas + '">',
      '  <div class="rd-free" style="--rd-w:' + v.canvasW + 'px;--rd-h:' + v.canvasH + 'px">',
      v.body,
      '  </div>',
      renderDock(),
      '</div>',
    ].join('\n');
  }
  return [
    '<div class="rd-stage" data-kind="panel" data-view="' + esc(v.group + '/' + v.id) + '" data-canvas="' + v.canvas + '">',
    '  <div class="rd-win" role="application" aria-label="' + esc(v.title) + '" style="--rd-w:' + v.canvasW + 'px;--rd-h:' + v.canvasH + 'px">',
    '    <header class="rd-tabs" role="toolbar" aria-label="面板页签">',
    '      <div class="rd-seg" role="tablist" aria-label="面板页签">' + renderTabs(v.tab) + '</div>',
    '    </header>',
    '    <main class="rd-content' + (v.flush ? ' flush' : '') + '" id="rd-content" role="tabpanel">',
    v.body,
    '    </main>',
    renderBand().split('\n').map((l) => '    ' + l).join('\n'),
    '  </div>',
    renderDock().split('\n').map((l) => '  ' + l).join('\n'),
    '</div>',
  ].join('\n');
}

function htmlDoc({ title, body, css, script }) {
  return [
    '<!doctype html>',
    '<html lang="zh-CN" data-theme="light">',
    '<head>',
    '<meta charset="utf-8">',
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    '<title>' + esc(title) + '</title>',
    '<script>' + THEME_HEAD_JS + '</script>',
    '<style>',
    css,
    '</style>',
    '</head>',
    '<body>',
    body,
    '<script>',
    script,
    '</script>',
    '</body>',
    '</html>',
    '',
  ].join('\n');
}

// ---------- 生成视图 ----------
fs.mkdirSync(OUT_VIEWS, { recursive: true });
for (const v of items) {
  const doc = htmlDoc({ title: v.title + ' · 一览原型', body: renderBody(v), css: allCss, script: shellJs });
  fs.writeFileSync(path.join(OUT_VIEWS, v.file), doc);
}
// 清理过期生成物：views/ 顶层不再对应任何源片段的 <group>--<id>.html（仅匹配生成物命名模式的文件，不触碰其它文件）
const currentFiles = new Set(items.map((v) => v.file));
const staleFiles = fs.readdirSync(OUT_VIEWS, { withFileTypes: true })
  .filter((f) => f.isFile() && /^[a-z0-9][a-z0-9_-]*--[a-z0-9][a-z0-9_-]*\.html$/.test(f.name) && !currentFiles.has(f.name))
  .map((f) => f.name).sort();
for (const f of staleFiles) fs.unlinkSync(path.join(OUT_VIEWS, f));

// ---------- 生成 index.html ----------
const groupNames = Array.from(new Set(items.map((v) => v.group)));
groupNames.sort((a, b) => {
  const ia = GROUP_ORDER.indexOf(a), ib = GROUP_ORDER.indexOf(b);
  if (ia !== -1 && ib !== -1) return ia - ib;
  if (ia !== -1) return -1;
  if (ib !== -1) return 1;
  return a.localeCompare(b);
});

const KIND_LABEL = { panel: '面板', free: '独立画布' };
function cardHtml(v) {
  const search = [v.title, v.group, v.id, v.kind, v.canvas, v.tab, v.domain, v.flush ? 'flush' : ''].join(' ').toLowerCase();
  const meta = [
    '<span>' + esc(v.group + '/' + v.id) + '</span>',
    '<span>' + KIND_LABEL[v.kind] + ' ' + v.canvas + '</span>',
  ];
  if (v.tab !== 'none') meta.push('<span>tab ' + esc(v.tab) + '</span>');
  if (v.flush) meta.push('<span>flush</span>');
  return '      <a class="rd-idx-card" href="views/' + esc(v.file) + '" data-rd-keep-theme data-group="' + esc(v.group) + '" data-search="' + esc(search) + '">\n' +
    '        <span class="rd-idx-card-title">' + esc(v.title) + '</span>\n' +
    '        <span class="rd-idx-card-meta">' + meta.join('') + '</span>\n' +
    '        <span class="rd-idx-card-file">views/' + esc(v.file) + '</span>\n' +
    '      </a>';
}

const sections = groupNames.map((g) => {
  const list = items.filter((v) => v.group === g);
  const info = GROUP_META[g] || { zh: g, desc: '' };
  return [
    '  <section class="rd-idx-group" data-group="' + esc(g) + '">',
    '    <div class="rd-idx-group-head">',
    '      <span class="rd-idx-group-zh">' + esc(info.zh) + '</span>',
    '      <code class="rd-idx-group-id">' + esc(g) + '</code>',
    '      <span class="rd-idx-group-count">' + list.length + ' 个视图</span>',
    info.desc ? '      <span class="rd-idx-group-desc">' + esc(info.desc) + '</span>' : '',
    '    </div>',
    '    <div class="rd-idx-grid">',
    list.map(cardHtml).join('\n'),
    '    </div>',
    '  </section>',
  ].filter(Boolean).join('\n');
}).join('\n');

const pills = groupNames.map((g) => {
  const info = GROUP_META[g] || { zh: g };
  return '<span class="rd-idx-pill">' + esc(info.zh) + ' <b>' + items.filter((v) => v.group === g).length + '</b></span>';
}).join('');

const indexBody = [
  '<div class="rd-index" data-rd-index>',
  '  <header class="rd-idx-head">',
  '    <div class="rd-idx-title-wrap">',
  '      <div class="rd-idx-kicker">一览 · YILAN · REDESIGN PROTOTYPES</div>',
  '      <h1 class="rd-idx-title">非设置页原型套件</h1>',
  '      <p class="rd-idx-sub">桌面 432×560 面板 / 1280×800 剪贴板弹出条与覆盖层 · 浅色 + 深色 · 单文件自包含 · 仅原型演示，不进入生产</p>',
  '    </div>',
  '    <div class="rd-idx-actions">',
  '      <label class="rd-idx-search"><svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="4.2"/><path d="m10.2 10.2 3 3"/></svg><input type="search" data-rd-search placeholder="搜索标题 / group / id / 标签" aria-label="搜索视图" autocomplete="off"></label>',
  '      <button type="button" class="rd-idx-theme" data-rd-theme-toggle aria-label="切换深浅色" title="切换深浅色" aria-pressed="false">',
  '        <svg class="rd-ic-sun" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="2.6"/><path d="M8 1.8v1.4M8 12.8v1.4M1.8 8h1.4M12.8 8h1.4M3.6 3.6l1 1M11.4 11.4l1 1M12.4 3.6l-1 1M4.6 11.4l-1 1"/></svg>',
  '        <svg class="rd-ic-moon" viewBox="0 0 16 16" aria-hidden="true"><path d="M13.2 9.6A5.4 5.4 0 0 1 6.4 2.8a5.4 5.4 0 1 0 6.8 6.8z"/></svg>',
  '        <span data-rd-theme-label>深色</span>',
  '      </button>',
  '    </div>',
  '  </header>',
  '  <div class="rd-idx-stats">',
  '    <span class="rd-idx-pill">共 <b>' + items.length + '</b> 个视图</span>',
  '    <span class="rd-idx-pill"><b>' + groupNames.length + '</b> 个分组</span>',
  '    ' + pills,
  '    <span class="rd-idx-shown" data-rd-shown aria-live="polite"></span>',
  '  </div>',
  sections,
  '  <div class="rd-idx-empty" data-rd-empty hidden>没有匹配的视图，换个关键词试试。</div>',
  '  <footer class="rd-idx-foot">重新生成：<code>node .open-design/redesign/build.mjs</code> · 片段源：<code>src/views/&lt;group&gt;/&lt;NN-id&gt;.html</code> · 域样式：<code>src/domains/&lt;domain&gt;.css</code></footer>',
  '</div>',
].join('\n');

const INDEX_SCRIPT = [
  '(function () {',
  '  var root = document.documentElement;',
  '  var total = document.querySelectorAll(".rd-idx-card").length;',
  '  function currentTheme() { return root.getAttribute("data-theme") === "dark" ? "dark" : "light"; }',
  '  function syncUrl(theme) {',
  '    try {',
  '      var url = new URL(location.href);',
  '      if (theme === "dark") url.searchParams.set("theme", "dark"); else url.searchParams.delete("theme");',
  '      history.replaceState(null, "", url.pathname + url.search + url.hash);',
  '    } catch (e) {}',
  '  }',
  '  function syncChrome() {',
  '    var dark = currentTheme() === "dark";',
  '    document.querySelectorAll("a[data-rd-keep-theme]").forEach(function (a) {',
  '      if (!a.dataset.rdBaseHref) a.dataset.rdBaseHref = a.getAttribute("href") || "";',
  '      var base = a.dataset.rdBaseHref;',
  '      a.setAttribute("href", dark ? base + "?theme=dark" : base);',
  '    });',
  '    var btn = document.querySelector("[data-rd-theme-toggle]");',
  '    if (btn) {',
  '      btn.setAttribute("aria-pressed", dark ? "true" : "false");',
  '      btn.setAttribute("title", dark ? "当前深色，点击切换到浅色" : "当前浅色，点击切换到深色");',
  '      btn.setAttribute("aria-label", btn.getAttribute("title"));',
  '    }',
  '    var label = document.querySelector("[data-rd-theme-label]");',
  '    if (label) label.textContent = dark ? "浅色" : "深色";',
  '  }',
  '  document.addEventListener("click", function (e) {',
  '    var btn = e.target && e.target.closest ? e.target.closest("[data-rd-theme-toggle]") : null;',
  '    if (!btn) return;',
  '    var next = currentTheme() === "dark" ? "light" : "dark";',
  '    root.setAttribute("data-theme", next);',
  '    syncUrl(next);',
  '    syncChrome();',
  '  });',
  '  var input = document.querySelector("[data-rd-search]");',
  '  if (input) {',
  '    input.addEventListener("input", function () {',
  '      var terms = input.value.trim().toLowerCase().split(/\\s+/).filter(Boolean);',
  '      var visible = 0;',
  '      document.querySelectorAll(".rd-idx-card").forEach(function (card) {',
  '        var hay = card.getAttribute("data-search") || "";',
  '        var ok = terms.every(function (t) { return hay.indexOf(t) !== -1; });',
  '        card.hidden = !ok;',
  '        if (ok) visible++;',
  '      });',
  '      document.querySelectorAll(".rd-idx-group").forEach(function (sec) {',
  '        sec.hidden = !sec.querySelector(".rd-idx-card:not([hidden])");',
  '      });',
  '      var empty = document.querySelector("[data-rd-empty]");',
  '      if (empty) empty.hidden = visible !== 0;',
  '      var shown = document.querySelector("[data-rd-shown]");',
  '      if (shown) shown.textContent = terms.length ? "显示 " + visible + " / " + total : "";',
  '    });',
  '  }',
  '  syncChrome();',
  '})();',
].join('\n');

const indexCss = tokensCss + '\n' + shellCss;
const indexDoc = htmlDoc({ title: '一览 · 非设置页原型套件', body: indexBody, css: indexCss, script: INDEX_SCRIPT });
fs.writeFileSync(path.join(ROOT, 'index.html'), indexDoc);

// ---------- 日志 ----------
console.log('构建完成：' + items.length + ' 个视图，' + domainFiles.length + ' 个域样式表');
for (const v of items) {
  console.log('  ' + v.file + '  [' + v.kind + (v.kind === 'panel' ? ' ' + v.canvas + (v.tab !== 'none' ? ' tab=' + v.tab : '') + (v.flush ? ' flush' : '') : ' ' + v.canvas) + ']  ← ' + v.src);
}
console.log('  index.html（' + groupNames.length + ' 个分组）');
if (staleFiles.length) console.log('  清理过期生成物 ' + staleFiles.length + ' 个：' + staleFiles.join(', '));
