#!/usr/bin/env node
// 批量抽原型规格（open-design odops spec）：.open-design/redesign/views/*.html → .open-design/impl-notes/<view>.spec.json
// 用法：node scripts/prototype-spec.mjs [--only panel--token,panel--network] [--out <dir>]
// 契约（docs/46 §1）：每个视图产出一份 od-spec/v1；任一视图失败 → exit 1。
// 兜底：只保留产品态锚点——位于 [data-demo-only] / demo 容器内的 data-od-id 从 spec.anchors 中剔除（原型源已清理，这里是防线）。
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const VIEWS_DIR = path.join(ROOT, ".open-design/redesign/views");
const DEFAULT_OUT = path.join(ROOT, ".open-design/impl-notes");
const EXCLUDED = new Set(["sample--demo.html"]);

function parseArgs(argv) {
  const opts = { only: null, out: DEFAULT_OUT, help: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--help" || a === "-h") opts.help = true;
    else if (a === "--only") opts.only = String(argv[++i] || "").split(",").map((s) => s.trim()).filter(Boolean);
    else if (a === "--out") opts.out = path.resolve(String(argv[++i] || ""));
    else throw new Error("未知参数：" + a);
  }
  return opts;
}

const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"]);
const DEMO_CLASS = /(^|\s)(clip-demo|demo-seg|rd-dock)(\s|$)/;

function isDemoAttrs(attrs, cls) {
  return "data-demo-only" in attrs || attrs["data-rd-chrome"] === "demo-only" || DEMO_CLASS.test(cls || "");
}

// 轻量 HTML 扫描：返回全部 / demo 容器内 / 产品态 data-od-id 集合（只扫标签，不建树）。
function scanAnchorIds(html) {
  const all = new Set();
  const demoIds = new Set();
  const stack = []; // { tag, demo }
  let demoDepth = 0;
  let i = 0;
  while (i < html.length) {
    const lt = html.indexOf("<", i);
    if (lt < 0) break;
    if (html.startsWith("<!--", lt)) { const e = html.indexOf("-->", lt + 4); i = e < 0 ? html.length : e + 3; continue; }
    if (html[lt + 1] === "!" || html[lt + 1] === "?") { const e = html.indexOf(">", lt); i = e < 0 ? html.length : e + 1; continue; }
    const m = /^<(\/?)([a-zA-Z][a-zA-Z0-9-]*)/.exec(html.slice(lt));
    if (!m) { i = lt + 1; continue; }
    let j = lt + m[0].length, q = null;
    while (j < html.length) { const c = html[j]; if (q) { if (c === q) q = null; } else if (c === '"' || c === "'") q = c; else if (c === ">") break; j++; }
    const openEnd = j + 1;
    const closing = m[1] === "/";
    const tag = m[2].toLowerCase();
    const rawAttrs = html.slice(lt + m[0].length, j);
    if (closing) {
      for (let k = stack.length - 1; k >= 0; k--) {
        if (stack[k].tag === tag) {
          while (stack.length > k) { const s = stack.pop(); if (s.demo) demoDepth--; }
          break;
        }
      }
      i = openEnd; continue;
    }
    if (tag === "script" || tag === "style") {
      const close = html.toLowerCase().indexOf("</" + tag, openEnd);
      i = close < 0 ? html.length : html.indexOf(">", close) + 1;
      continue;
    }
    const attrs = {};
    const re = /([^\s=/>]+)(?:\s*=\s*("([^"]*)"|'([^']*)'|([^\s>]+)))?/g; let a;
    while ((a = re.exec(rawAttrs))) attrs[a[1].toLowerCase()] = a[3] ?? a[4] ?? a[5] ?? "";
    const selfClose = rawAttrs.trim().endsWith("/") || VOID.has(tag);
    const demo = isDemoAttrs(attrs, attrs.class || "");
    if (attrs["data-od-id"]) {
      all.add(attrs["data-od-id"]);
      if (demo || demoDepth > 0) demoIds.add(attrs["data-od-id"]);
    }
    i = openEnd;
    if (!selfClose) { stack.push({ tag, demo }); if (demo) demoDepth++; }
  }
  const product = new Set([...all].filter((id) => !demoIds.has(id) && !id.startsWith("demo-only:")));
  return { all, demo: demoIds, product };
}

const opts = parseArgs(process.argv.slice(2));
if (opts.help) {
  console.log("用法：node scripts/prototype-spec.mjs [--only <view[,view]>] [--out <目录>]");
  console.log("默认批量：.open-design/redesign/views/*.html（排除 sample--demo）→ .open-design/impl-notes/<view>.spec.json");
  process.exit(0);
}

if (!fs.existsSync(VIEWS_DIR)) { console.error("FAIL 找不到原型视图目录：" + VIEWS_DIR); process.exit(1); }
let files = fs.readdirSync(VIEWS_DIR).filter((f) => f.endsWith(".html") && !EXCLUDED.has(f)).sort();
if (opts.only) {
  const wanted = new Set(opts.only.map((s) => (s.endsWith(".html") ? s : s + ".html")));
  const known = new Set(files);
  const unknown = [...wanted].filter((f) => !known.has(f));
  if (unknown.length) { console.error("FAIL --only 指定了不存在的视图：" + unknown.join(", ")); process.exit(1); }
  files = files.filter((f) => wanted.has(f));
}
fs.mkdirSync(opts.out, { recursive: true });

const summary = [];
let failures = 0;
let totalAnchors = 0;
let totalRemovedDemo = 0;

for (const file of files) {
  const view = path.basename(file, ".html");
  const inPath = path.join(VIEWS_DIR, file);
  const outPath = path.join(opts.out, view + ".spec.json");
  const { demo: demoIds, product } = scanAnchorIds(fs.readFileSync(inPath, "utf8"));
  // 浏览器渲染偶发未完成（anchor 读到 0）→ 按「产品态锚点集合必须与视图一致」守卫并重试。
  let ok = false;
  let removed = 0;
  let lastIssue = "";
  for (let attempt = 1; attempt <= 3 && !ok; attempt++) {
    removed = 0;
    const res = spawnSync("odops", ["spec", inPath, "--out", outPath, "--yes", "--wait", attempt === 1 ? "1500" : "2500"], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
    if (res.error || res.status !== 0) {
      lastIssue = "odops spec exit " + (res.status ?? "?") + " " + (res.error ? res.error.message : (res.stderr || res.stdout || "").trim().split("\n").slice(-4).join(" / "));
      continue;
    }
    let spec;
    try { spec = JSON.parse(fs.readFileSync(outPath, "utf8")); }
    catch (e) { lastIssue = "规格文件不可解析：" + e.message; continue; }
    if (!spec || spec.kind !== "od-spec/v1" || !spec.anchors || typeof spec.anchors !== "object") { lastIssue = "不是 od-spec/v1 或缺少 anchors"; continue; }
    for (const id of Object.keys(spec.anchors)) {
      if (demoIds.has(id) || id.startsWith("demo-only:")) { delete spec.anchors[id]; removed++; }
    }
    const ids = Object.keys(spec.anchors);
    const missing = [...product].filter((id) => !(id in spec.anchors));
    const extra = ids.filter((id) => !product.has(id));
    if (missing.length || extra.length) {
      lastIssue = "锚点集合与视图不一致（期望 " + product.size + "，spec " + ids.length + "，缺 " + missing.length + "，多 " + extra.length + (missing.length ? "：缺 " + missing.slice(0, 4).join(",") : "") + (extra.length ? "：多 " + extra.slice(0, 4).join(",") : "") + "）";
      continue;
    }
    if (removed > 0) fs.writeFileSync(outPath, JSON.stringify(spec, null, 2) + "\n");
    const count = ids.length;
    totalAnchors += count;
    totalRemovedDemo += removed;
    summary.push({ view, anchors: count, removedDemo: removed });
    console.log(view.padEnd(30) + " anchors=" + String(count).padEnd(4) + (removed ? " removedDemo=" + removed : "") + (attempt > 1 ? " retry=" + attempt : ""));
    ok = true;
  }
  if (!ok) { failures++; console.error("FAIL " + view + " " + lastIssue); }
}

console.log("sum: views=" + summary.length + " anchors=" + totalAnchors + " removedDemo=" + totalRemovedDemo + " failed=" + failures);
if (failures > 0) { console.error("结果：FAIL（" + failures + " 个视图 spec 失败）"); process.exit(1); }
console.log("结果：OK（" + summary.length + " 份 spec 已写 " + opts.out + "）");
process.exit(0);
