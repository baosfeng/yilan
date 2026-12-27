#!/usr/bin/env node
// 原型 ↔ 生产 机器对表（open-design odops parity）：docs/46 §2 路由映射，不依赖 daemon。
// 用法：node scripts/prototype-parity.mjs --base http://127.0.0.1:1420 [--only panel--token,panel--network] [--json] [--tol 3]
// 判据：odops parity 退出码 0（P0 = 0）且实现锚点数 == spec 锚点数（counts.total 是差异条数，不是锚点数）。
// 缺实现页 / 占位映射明确 SKIP 并给原因，不计为通过；--strict 时任何 SKIP 也 exit 1。--include-placeholders 可临时跑占位 URL。
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const VIEWS_DIR = path.join(ROOT, ".open-design/redesign/views");
const DEFAULT_SPEC_DIR = path.join(ROOT, ".open-design/impl-notes");

// docs/46 §2 「原型视图 ↔ 生产路由映射」表。query 以 ? 开头；placeholder 标记「参数未定、等域定并写交接」。
const ROUTES = {
  "panel--network": { query: "?tab=network" },
  "panel--system": { query: "?tab=system" },
  "panel--token": { query: "?tab=token" },
  "panel--billing": { query: "?tab=billing" },
  "panel--network-process": { query: "?tab=network&detail=network-process" },
  "panel--billing-expanded": { query: "?tab=billing&detail=ollama" },
  "panel--billing-merged": { query: "?tab=billing&detail=merged&kind=claude" },
  "panel--billing-empty": { query: "?tab=billing&detail=empty" },
  "system--cpu": { query: "?tab=system&detail=cpu" },
  "system--gpu": { query: "?tab=system&detail=gpu" },
  "system--memory": { query: "?tab=system&detail=memory" },
  "system--disk": { query: "?tab=system&detail=disk" },
  "system--pressure": { query: "?tab=system&detail=pressure" },
  "system--sensors": { query: "?tab=system&detail=sensors" },
  "system--process-tree": { query: "?tab=system&detail=process-tree" },
  "system--history-export": { query: "?tab=system&detail=history-export" },
  "system--process-detail": { query: "?tab=system&detail=process-detail" },
  "billing--instances": { query: "?tab=billing&detail=instances" },
  "billing--credential-dialog": { query: "?tab=billing&detail=credential" },
  "billing--usage-chart": { query: "?tab=billing&detail=usage-chart" },
  "billing--detail-quota-claude": { query: "?tab=billing&detail=quota-claude" },
  "billing--detail-quota-codex": { query: "?tab=billing&detail=quota-codex" },
  "billing--detail-quota-cursor": { query: "?tab=billing&detail=quota-cursor" },
  "billing--detail-balance-deepseek": { query: "?tab=billing&detail=balance-deepseek" },
  "billing--detail-balance-moonshot": { query: "?tab=billing&detail=balance-moonshot" },
  "billing--detail-key-openrouter": { query: "?tab=billing&detail=key-openrouter" },
  "billing--detail-error-open-design": { query: "?tab=billing&detail=error-open-design" },
  "token--detail-cache": { query: "?tab=token&detail=cache" },
  "token--detail-bucket": { query: "?tab=token&detail=bucket" },
  "token--detail-hourly": { query: "?tab=token&detail=hourly" },
  "token--detail-trend": { query: "?tab=token&detail=trend" },
  "token--distro": { query: "?tab=token&detail=distro" },
  "global--shortcuts-sheet": { query: "?shortcuts=1" },
  "global--onboarding": { query: "?tab=network&onboarding=1" },
};
// clipboard 域：独立弹出条窗口 ?window=clipboard-popup；clipview 只在 DEV mock 下生效（生产不带该参数）。
// 特殊视图：search 需给初始查询词（否则建议条/高亮锚点不出现）；lock/empty 走 mock 的全局状态开关。
const CLIP_VIEW_QUERY = {
  "popup-search": "?window=clipboard-popup&clipview=popup-search&clipq=ui",
  "popup-lock": "?window=clipboard-popup&clip=locked&clipview=popup-lock",
  "popup-empty": "?window=clipboard-popup&clip=empty&clipview=popup-empty",
};
for (const id of ["popup-default", "popup-search", "popup-favorites", "popup-filters", "popup-preview", "popup-actions", "popup-stack", "popup-snippets", "popup-organize", "popup-trash", "popup-confirm", "popup-import", "popup-lock", "popup-empty"]) {
  ROUTES["clipboard--" + id] = { query: CLIP_VIEW_QUERY[id] || ("?window=clipboard-popup&clipview=" + id) };
}
// snip 开发直达（dev mock）：真实运行时走 ?overlay=<sessionId>&display=&scale=…（覆盖层 / 再标注窗）
// 与 ?overlay=history-gallery|pin-manager&display=0&scale=1（浮层窗口）；原型 parity 用 demo=<view> 预置状态。
const SNIP_DEMO = "?overlay=demo&display=0&scale=1&demo=";
const SNIP_ROUTES = {
  "overlay-select": SNIP_DEMO + "select",
  "overlay-window": SNIP_DEMO + "window",
  "overlay-annotate": SNIP_DEMO + "annotate",
  "overlay-options": SNIP_DEMO + "options",
  "overlay-text": SNIP_DEMO + "text",
  "overlay-ocr-flow": SNIP_DEMO + "ocr-flow",
  "ocr-panel": SNIP_DEMO + "ocr-panel",
  "overlay-scroll": SNIP_DEMO + "scroll",
  "overlay-multi": SNIP_DEMO + "multi",
  "overlay-delay": SNIP_DEMO + "delay&countdown=3000",
  "overlay-quick": SNIP_DEMO + "quick",
  "overlay-hints": SNIP_DEMO + "hints",
  "overlay-pin-edit": SNIP_DEMO + "pin-edit&pinEdit=1",
  "pin-window": SNIP_DEMO + "pin-window",
  "pin-menu": SNIP_DEMO + "pin-menu",
  "history-gallery": "?overlay=history-gallery&display=0&scale=1&demo=history-gallery",
  "pin-manager": "?overlay=pin-manager&display=0&scale=1&demo=pin-manager",
};
for (const [id, query] of Object.entries(SNIP_ROUTES)) ROUTES["snip--" + id] = { query };
ROUTES["clipboard--popup-spec"] = { skip: "演示规格页（data-demo-only），不进产品界面，无 parity 基线" };
ROUTES["snip--snip-spec"] = { skip: "演示规格页（data-demo-only），不进产品界面，无 parity 基线" };

const EXCLUDED = new Set(["sample--demo.html"]);

function parseArgs(argv) {
  const opts = { base: "http://127.0.0.1:1420", only: null, json: false, tol: 3, specDir: DEFAULT_SPEC_DIR, includePlaceholders: false, strict: false, help: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--base") opts.base = String(argv[++i] || "");
    else if (a === "--only") opts.only = String(argv[++i] || "").split(",").map((s) => s.trim()).filter(Boolean);
    else if (a === "--json") opts.json = true;
    else if (a === "--tol") opts.tol = Number(argv[++i]);
    else if (a === "--spec-dir") opts.specDir = path.resolve(String(argv[++i] || ""));
    else if (a === "--include-placeholders") opts.includePlaceholders = true;
    else if (a === "--strict") opts.strict = true;
    else if (a === "--help" || a === "-h") opts.help = true;
    else throw new Error("未知参数：" + a);
  }
  if (!/^https?:\/\//.test(opts.base)) throw new Error("--base 需为 http(s) URL（当前 " + opts.base + "）");
  if (!isFinite(opts.tol) || opts.tol < 0) throw new Error("--tol 需为 ≥ 0 的数字");
  return opts;
}

function joinUrl(base, query) {
  const u = new URL(base);
  if (!u.pathname.endsWith("/") && u.pathname !== "") u.pathname = u.pathname.replace(/\/+$/, "") + "/";
  const q = query.startsWith("?") ? query.slice(1) : query;
  return u.origin + u.pathname + "?" + q;
}

let opts;
try { opts = parseArgs(process.argv.slice(2)); }
catch (e) { console.error("用法错误：" + e.message); console.error("用法：node scripts/prototype-parity.mjs --base http://127.0.0.1:1420 [--only viewA,viewB] [--json] [--tol 3]"); process.exit(2); }
if (opts.help) {
  console.log("用法：node scripts/prototype-parity.mjs --base http://127.0.0.1:1420 [--only panel--token,panel--network] [--json] [--tol 3]");
  console.log("  --spec-dir <dir>          spec.json 目录（默认 .open-design/impl-notes）");
  console.log("  --include-placeholders    占位映射也尝试跑（默认 SKIP）");
  console.log("  --strict                  有任何 SKIP 也 exit 1");
  process.exit(0);
}

if (!fs.existsSync(VIEWS_DIR)) { console.error("FAIL 找不到原型视图目录：" + VIEWS_DIR); process.exit(1); }
let views = fs.readdirSync(VIEWS_DIR).filter((f) => f.endsWith(".html") && !EXCLUDED.has(f)).map((f) => path.basename(f, ".html")).sort();
if (opts.only) {
  const wanted = new Set(opts.only);
  const unknown = [...wanted].filter((v) => !views.includes(v));
  if (unknown.length) { console.error("FAIL --only 指定了不存在的视图：" + unknown.join(", ")); process.exit(2); }
  views = views.filter((v) => wanted.has(v));
}

const results = [];
function emit() {
  const summary = {
    total: results.length,
    passed: results.filter((r) => r.status === "PASS").length,
    failed: results.filter((r) => r.status === "FAIL").length,
    errors: results.filter((r) => r.status === "ERROR").length,
    skipped: results.filter((r) => r.status === "SKIP").length,
    p0: results.reduce((n, r) => n + (r.p0 || 0), 0),
    diffs: results.reduce((n, r) => n + (r.diffs || 0), 0),
  };
  if (opts.json) { console.log(JSON.stringify({ base: opts.base, tol: opts.tol, results, summary }, null, 2)); return summary; }
  for (const r of results) {
    if (r.status === "SKIP") console.log("SKIP " + r.view.padEnd(32) + r.reason);
    else if (r.status === "PASS") console.log("PASS " + r.view.padEnd(32) + "p0=0 p1=" + r.p1 + " diffs=" + r.diffs + " anchors=" + r.anchorsImpl + "/" + r.anchorsSpec + (r.placeholder ? "  [placeholder]" : "") + "  " + r.url);
    else console.log((r.status === "ERROR" ? "ERROR " : "FAIL ") + r.view.padEnd(31) + "p0=" + (r.p0 ?? "?") + " diffs=" + (r.diffs ?? "?") + " anchors=" + (r.anchorsImpl ?? "?") + "/" + r.anchorsSpec + "  " + (r.note || r.url));
  }
  console.log("sum: total=" + summary.total + " pass=" + summary.passed + " fail=" + summary.failed + " error=" + summary.errors + " skip=" + summary.skipped + " p0=" + summary.p0 + " diffs=" + summary.diffs);
  console.log("note: SKIP 不计为通过；PASS 判据 = parity exit 0（P0=0）且实现锚点数等于 spec 锚点数");
  return summary;
}

for (const view of views) {
  const route = ROUTES[view];
  const baseResult = { view, status: "SKIP", url: null, placeholder: false };
  if (!route) { results.push({ ...baseResult, reason: "未在 docs/46 路由映射表中（scripts/prototype-parity.mjs ROUTES）" }); continue; }
  if (route.skip) { results.push({ ...baseResult, reason: route.skip }); continue; }
  if (route.placeholder && !opts.includePlaceholders) { results.push({ ...baseResult, placeholder: true, reason: route.reason }); continue; }

  const specPath = path.join(opts.specDir, view + ".spec.json");
  if (!fs.existsSync(specPath)) {
    results.push({ ...baseResult, status: "ERROR", note: "缺 spec：" + specPath + "（先跑 node scripts/prototype-spec.mjs）" });
    continue;
  }
  let specAnchors = null;
  try { specAnchors = Object.keys(JSON.parse(fs.readFileSync(specPath, "utf8")).anchors || {}).length; }
  catch (e) { results.push({ ...baseResult, status: "ERROR", note: "spec 不可解析：" + e.message }); continue; }

  const url = joinUrl(opts.base, route.placeholder || route.query);
  // agent-browser 偶发启动失败（无 JSON 输出）→ 重试；有 JSON 的失败是真实差异，不重试。
  let res = null;
  let parsed = null;
  for (let attempt = 1; attempt <= 3; attempt++) {
    res = spawnSync("odops", ["parity", specPath, url, "--tol", String(opts.tol), "--json"], { encoding: "utf8", maxBuffer: 128 * 1024 * 1024 });
    try { parsed = JSON.parse((res.stdout || "").trim()); } catch (e) { parsed = null; }
    if (parsed && parsed.counts) break;
  }
  if (!parsed || !parsed.counts) {
    results.push({ ...baseResult, status: "ERROR", url, placeholder: !!route.placeholder, anchorsSpec: specAnchors, note: "odops parity 无 JSON 输出（exit " + (res.status ?? "?") + "）：" + ((res.stderr || res.stdout || "").trim().split("\n").slice(-4).join(" / ") || res.error?.message || "") });
    continue;
  }
  const anchorsImpl = parsed.impl ? parsed.impl.anchors : null;
  const anchorsProto = parsed.proto ? parsed.proto.anchors : null;
  const anchorsEqual = anchorsImpl === specAnchors && anchorsProto === specAnchors;
  const p0 = parsed.counts.P0 || 0;
  const p1 = parsed.counts.P1 || 0;
  const diffs = parsed.counts.total || 0;
  const passed = res.status === 0 && p0 === 0 && anchorsEqual;
  const rec = {
    ...baseResult, status: passed ? "PASS" : "FAIL", url, placeholder: !!route.placeholder,
    exitCode: res.status, p0, p1, diffs, anchorsSpec: specAnchors, anchorsProto, anchorsImpl, anchorsEqual,
    warnings: parsed.warnings || [],
  };
  if (!passed) {
    const reasons = [];
    if (res.status !== 0) reasons.push("exit=" + res.status);
    if (p0 !== 0) reasons.push("P0=" + p0);
    if (!anchorsEqual) reasons.push("锚点数不等（spec=" + specAnchors + " proto=" + anchorsProto + " impl=" + anchorsImpl + "）");
    rec.note = reasons.join("; ");
    rec.topDiffs = (parsed.diffs || []).slice(0, 8).map((d) => "[" + d.level + "] " + d.anchor + " " + d.what);
  }
  results.push(rec);
}

const summary = emit();
if (summary.failed > 0 || summary.errors > 0) process.exit(1);
if (opts.strict && summary.skipped > 0) process.exit(1);
process.exit(0);
