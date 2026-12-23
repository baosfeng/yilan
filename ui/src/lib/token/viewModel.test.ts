/** Token 视图模型纯函数单测：来源份额 / 主屏卡片 / 柱图几何 / 分布行 / 状态行。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import type { TokenBucket, TokenSnapshot, TokenUsage } from "./types.ts";
import {
  blockView,
  bucketLabel,
  buildMainBars,
  cacheStripView,
  chartAxis,
  distroColor,
  distroRowViews,
  familyViews,
  heroView,
  sourceChips,
  sourceShare,
  sparkPath,
  stackedBarsModel,
  statusModel,
} from "./viewModel.ts";

function usage(uncached: number, output: number, cache: number, write = 0): TokenUsage {
  return { uncached_in: uncached, output, cache_read: cache, cache_write: write };
}

function bucket(label: string, value: TokenUsage | null, requests: number, previous: TokenUsage | null = null): TokenBucket {
  return { label, start_ms: 0, usage: value, requests, previous };
}

function snapshot(patch: Partial<TokenSnapshot> = {}): TokenSnapshot {
  const base: TokenSnapshot = {
    range: "today",
    generated_ms: 1_797_163_738_000,
    source: "all",
    sources: [
      { source: "dsh", label: "DSH", totals: { usage: usage(400, 100, 600), requests: 30 }, sessions: 3, cost: 1, unpriced_requests: 0 },
      { source: "codex", label: "Codex", totals: { usage: usage(100, 50, 150), requests: 10 }, sessions: 1, cost: null, unpriced_requests: 10 },
    ],
    totals: { usage: usage(500, 150, 750), requests: 40 },
    previous: { usage: usage(1000, 300, 1500), requests: 80 },
    cache_hit_rate: 0.6,
    cache_hit_rate_previous: 0.5,
    series: [
      bucket("07", null, 0, usage(10, 5, 20)),
      bucket("08", usage(100, 30, 120), 8, usage(100, 20, 80)),
      bucket("09", usage(200, 60, 300), 12, usage(150, 40, 220)),
    ],
    previous_series: [],
    distro: [
      { key: "look", label: "look", color_index: 0, usage: usage(100, 40, 260), requests: 12, sessions: 2, share: 0.5, cost: 1.2 },
      { key: "skills", label: "skills", color_index: 1, usage: usage(50, 20, 130), requests: 6, sessions: 1, share: 0.25, cost: null },
    ],
    summary: { usage: usage(500, 150, 750), requests: 40, sessions: 4 },
    sparklines: { uncached_in: [1, 2, 3], output: [2, 2, 4], cache_read: [10, 20, 15], requests: [1, 3, 2] },
    cost: { input: 1, output: 1, cache_read: 1, cache_write: 0, total: 3, cache_saved: 2, priced_events: 9, unpriced_events: 1 },
    cost_previous: null,
    cost_currency: "USD",
    unpriced_models: ["a/b"],
    blocks: {
      start_ms: 0,
      end_ms: 0,
      label: "20:00–次日 01:00",
      elapsed_ms: 1,
      remaining_ms: 2 * 3600_000 + 22 * 60_000,
      totals: { usage: usage(300, 100, 600), requests: 9, sessions: 1, cost: 0.39 },
      previous: null,
      hours: [
        { label: "20:00", start_ms: 0, usage: usage(100, 30, 200), cost: 0.1 },
        { label: "21:00", start_ms: 1, usage: usage(50, 10, 80), cost: 0.05 },
        { label: "22:00", start_ms: 2, usage: null, cost: null },
      ],
      burn_window_ms: 1,
      burn_tokens_per_min: 15_3000,
      burn_cost_per_hour: 0.15,
      projected_tokens: 45_830_000,
      projected_cost: 0.75,
      unpriced_events: 0,
    },
  };
  return { ...base, ...patch };
}

test("来源份额：chips 标题带真实占比，分母取全量 sources；补当前未知来源", () => {
  const snap = snapshot();
  assert.ok(Math.abs((sourceShare(snap, "dsh") ?? 0) - 1100 / 1400) < 1e-9);
  assert.equal(sourceShare(snap, "all"), 1);
  assert.equal(sourceShare(snap, "missing"), null);
  const chips = sourceChips(snap, "gemini", true);
  assert.deepEqual(chips.map((chip) => chip.id), ["all", "dsh", "codex", "gemini"]);
  assert.equal(chips[1].title, "DSH · 占 79%");
  assert.equal(chips[2].title, "Codex · 占 21%");
  const distroChips = sourceChips(snap, "all", false);
  assert.equal(distroChips[1].title, "DSH");
  assert.deepEqual(sourceChips(null, "all", true), [{ id: "all", label: "全部", title: "全部来源", share: null }]);
});

test("hero / 四指标卡：有数据用真实值，空数据全部「—」不补 0", () => {
  const view = heroView(snapshot(), "today", "USD");
  assert.equal(view.label, "总 Token · 今日");
  assert.equal(view.value, "1400");
  assert.equal(view.showUnit, true);
  assert.equal(view.deltaTone, "down");
  assert.ok(view.deltaText.includes("↓"));
  assert.equal(view.sub, "成本 $3.00 · 40 请求 · 60.0% 命中");

  const families = familyViews(snapshot());
  assert.equal(families[0].value, "500");
  assert.equal(families[0].share, "占 35.7%");
  assert.equal(families[3].value, "40");
  assert.equal(families[3].share, "窗口内");

  const empty = snapshot({ totals: { usage: usage(0, 0, 0), requests: 0 }, previous: { usage: usage(0, 0, 0), requests: 0 }, cache_hit_rate: null, cost: null });
  const emptyHero = heroView(empty, "days7", "USD");
  assert.equal(emptyHero.value, "—");
  assert.equal(emptyHero.showUnit, false);
  assert.equal(emptyHero.sub, "成本 — · — 请求 · — 命中");
  assert.equal(emptyHero.deltaText, "较上一周期 —");
  assert.equal(heroView(null, "today", "USD").value, "—");
  assert.deepEqual(familyViews(empty).map((family) => family.value), ["—", "—", "—", "—"]);
  assert.equal(familyViews(empty)[0].share, "占 —");
});

test("缓存条 / 5h 块：null 一律「—」，有数据按原型文案格式化", () => {
  const strip = cacheStripView(snapshot(), "USD");
  assert.equal(strip.rate, "60.0%");
  assert.equal(strip.read, "750");
  assert.equal(strip.uncached, "500");
  assert.equal(strip.saved, "$2.00");
  assert.equal(strip.title, "命中率 60.0% · 缓存读 / 未缓存 = 1.5×");
  const emptyStrip = cacheStripView(null, "USD");
  assert.equal(emptyStrip.rate, "—");
  assert.equal(emptyStrip.saved, "—");

  const block = blockView(snapshot().blocks, "USD");
  assert.equal(block.label, "20:00–次日 01:00");
  assert.equal(block.remain, "2 小时 22 分");
  assert.equal(block.used, "1000");
  assert.equal(block.usedCost, "$0.39");
  assert.equal(block.burn, "15.3 万/min");
  assert.equal(block.burnCost, "$0.15/h");
  assert.equal(block.predicted, "4,583 万");
  assert.equal(block.predictedCost, "$0.75");
  assert.deepEqual(block.hours.map((hour) => hour.height), ["11.0px", "4.7px", "2px"]);
  assert.equal(block.hours[2].empty, true);
  const emptyBlock = blockView(null, "USD");
  assert.equal(emptyBlock.used, "—");
  assert.equal(emptyBlock.burn, "—");
  assert.equal(emptyBlock.predictedCost, "—");
});

test("bucketLabel / sparkPath / chartAxis：今日小时补 :00，空序列不画线", () => {
  assert.equal(bucketLabel("15", "today"), "15:00");
  assert.equal(bucketLabel("15:00", "today"), "15:00");
  assert.equal(bucketLabel("12/23", "days7"), "12/23");
  assert.equal(sparkPath([]), null);
  assert.equal(sparkPath([5]), "M0.0,24.0");
  assert.equal(sparkPath([1, 2, 3]).startsWith("M0.0,24.0 L35.0,14.0"), true);
  assert.equal(Number.isNaN(Number(sparkPath([1])?.includes("NaN"))), false);
  assert.equal(sparkPath([1])?.includes("NaN"), false);
  assert.deepEqual(chartAxis("today", []), ["00:00", "04:00", "08:00", "12:00", "16:00", "20:00", "现在"]);
  assert.deepEqual(chartAxis("days7", ["a", "b", "c", "d", "e", "f", "g"]), ["a", "b", "c", "d", "e", "f", "现在"]);
  assert.deepEqual(chartAxis("days30", Array.from({ length: 30 }, (_, i) => `d${i}`)), ["d0", "d5", "d10", "d15", "d20", "d25", "现在"]);
});

test("buildMainBars：堆叠 / 对比 / 上期 / 请求数 / 空桶", () => {
  const series = snapshot().series;
  const stacked = buildMainBars({ series, range: "today", mode: "stacked", metric: "tokens", primary: "current" });
  assert.equal(stacked.length, 3);
  assert.equal(stacked[0].label, "07:00");
  assert.equal(stacked[0].primitives[0].className, "empty-col");
  assert.equal(stacked[0].ariaLabel, "07:00 · 无会话 · 打开单桶详情");
  assert.equal(stacked[1].primitives.length, 3);
  assert.deepEqual(stacked[1].primitives.map((p) => p.fill), ["var(--purple-fill)", "var(--success-fill)", "var(--accent)"]);
  assert.ok(Number(stacked[2].primitives[2].height) > Number(stacked[1].primitives[2].height));

  const compare = buildMainBars({ series, range: "today", mode: "compare", metric: "tokens", primary: "current" });
  assert.equal(compare[1].primitives.length, 4);
  assert.equal(compare[1].primitives[3].key, "prev");
  assert.equal(compare[1].primitives[3].fill, "var(--ink-3)");

  const previous = buildMainBars({ series, range: "today", mode: "stacked", metric: "tokens", primary: "previous" });
  assert.equal(previous[0].primitives.length, 3);
  assert.equal(previous[0].primitives[0].className, undefined);

  const requests = buildMainBars({ series, range: "today", mode: "stacked", metric: "requests", primary: "current" });
  assert.equal(requests[0].primitives[0].className, "empty-col");
  assert.equal(requests[1].primitives.length, 1);
  assert.equal(requests[1].primitives[0].rx, "1.5");
  assert.deepEqual(buildMainBars({ series: [], range: "today", mode: "stacked", metric: "tokens", primary: "current" }), []);
});

test("stackedBarsModel：三段堆叠柱、空列、刻度与选中态", () => {
  const model = stackedBarsModel({
    series: snapshot().series,
    range: "today",
    width: 392,
    selected: 1,
    plotHeight: 184,
    axisHeight: 20,
    top: 6,
    maxBarWidth: 17,
    labelOffset: 14,
  });
  assert.equal(model.width, 392);
  assert.equal(model.svgHeight, 210);
  assert.equal(model.bars.length, 3);
  assert.equal(model.bars[0].empty, true);
  assert.equal(model.bars[0].emptyRect?.height, "3");
  assert.equal(model.bars[1].selected, true);
  assert.equal(model.bars[1].segments.length, 3);
  assert.equal(model.bars[1].showLabel, true);
  assert.deepEqual(model.ticks.map((tick) => tick.text), ["0", "280", "560"]);
  assert.equal(model.gridY.length, 4);
  const wide = stackedBarsModel({
    series: Array.from({ length: 30 }, (_, i) => bucket(String(i), usage(1, 1, 1), 1)),
    range: "days30",
    width: 10,
    selected: 29,
    plotHeight: 236,
    axisHeight: 27,
    top: 6,
    maxBarWidth: 14,
    labelOffset: 19,
  });
  assert.equal(wide.width, 260);
  assert.equal(wide.bars[0].showLabel, true);
  assert.equal(wide.bars[1].showLabel, false);
  assert.equal(wide.bars[4].showLabel, true);
});

test("distroRowViews：行颜色 / 展开三段 / 成本 null → 「—」", () => {
  assert.equal(distroColor(0), "var(--accent)");
  assert.equal(distroColor(8), "var(--accent)");
  const rows = distroRowViews(snapshot().distro, "USD", 0.5, "look");
  assert.equal(rows[0].color, "var(--accent)");
  assert.equal(rows[0].expanded, true);
  assert.equal(rows[0].total, "400");
  assert.equal(rows[0].cost, "$1.20");
  assert.equal(rows[0].share, "50.0%");
  assert.equal(rows[0].microWidth, "100.0%");
  assert.equal(rows[0].dexId, "tk-dex-0");
  assert.deepEqual(rows[0].parts.map((part) => part.value), ["260", "100", "40"]);
  assert.equal(rows[0].parts[0].pct, "65.0%");
  assert.equal(rows[1].cost, "—");
  assert.equal(rows[1].expanded, false);
  assert.equal(distroRowViews([], "USD", 1, null).length, 0);
});

test("statusModel：可用 / 索引中 / 失败 / 缺失", () => {
  const now = 1_797_163_738_000;
  const ok = statusModel({ available: true, error: null, indexing: false, indexed_files: 1284, total_files: 1302, event_count: 38412, last_scan_ms: now - 120_000 }, null, now);
  assert.equal(ok.short, "1,284/1,302 文件 · 38,412 事件 · 2 分钟前");
  assert.equal(ok.distro, "1,284 文件 · 38,412 事件 · 2 分钟前");
  assert.equal(ok.refreshedShort, "已刷新 · 1,284/1,302 文件 · 38,412 事件");
  assert.ok(ok.full.startsWith("已索引 1,284 / 1,302 文件"));
  assert.equal(statusModel(null, "boom").short, "数据源状态不可用 · boom");
  assert.equal(statusModel(null, null).short, "数据源状态不可用 · —");
  assert.equal(statusModel({ available: false, error: "无索引", indexing: false, indexed_files: 0, total_files: 0, event_count: 0, last_scan_ms: null }, null).short, "数据源不可用 · 无索引");
  assert.equal(statusModel({ available: true, error: null, indexing: true, indexed_files: 3, total_files: 10, event_count: 0, last_scan_ms: null }, null).short, "索引中 · 3 / 10 文件");
});
