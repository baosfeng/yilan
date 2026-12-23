/** Token 路由参数纯逻辑单测：视图白名单 / 参数清理 / 桶索引 / 返回上下文。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  backLabel,
  backNav,
  buildNav,
  normalizeDimension,
  normalizeRange,
  parseBucketIndex,
  parseFrom,
  parseNav,
  resolveView,
  trendLinkRange,
} from "./routes.ts";

test("resolveView：detail 白名单优先，旧 ?screen=distro 兼容为分布屏", () => {
  assert.equal(resolveView("cache", null), "cache");
  assert.equal(resolveView("bucket", null), "bucket");
  assert.equal(resolveView("hourly", null), "hourly");
  assert.equal(resolveView("trend", null), "trend");
  assert.equal(resolveView("distro", null), "distro");
  assert.equal(resolveView(null, "distro"), "distro");
  assert.equal(resolveView(null, null), "overview");
  assert.equal(resolveView("bogus", null), "overview");
  assert.equal(resolveView("bogus", "distro"), "distro");
});

test("normalizeRange / normalizeDimension：非法值回落默认", () => {
  assert.equal(normalizeRange("days7"), "days7");
  assert.equal(normalizeRange("days30"), "days30");
  assert.equal(normalizeRange("week"), "today");
  assert.equal(normalizeRange(undefined), "today");
  assert.equal(normalizeDimension("model"), "model");
  assert.equal(normalizeDimension("session"), "session");
  assert.equal(normalizeDimension("foo"), "project");
});

test("parseBucketIndex：白名单索引 + 今日默认 15 时 / 其它默认最新桶", () => {
  assert.equal(parseBucketIndex("3", 24, "today"), 3);
  assert.equal(parseBucketIndex("23", 24, "today"), 23);
  assert.equal(parseBucketIndex("24", 24, "today"), 15);
  assert.equal(parseBucketIndex("-1", 24, "today"), 15);
  assert.equal(parseBucketIndex("abc", 24, "today"), 15);
  assert.equal(parseBucketIndex(undefined, 24, "today"), 15);
  assert.equal(parseBucketIndex(undefined, 7, "days7"), 6);
  assert.equal(parseBucketIndex("9", 7, "days7"), 6);
  assert.equal(parseBucketIndex("0", 0, "today"), 0);
});

test("buildNav：默认值不进 URL；screen 显式删除；详情带各自参数", () => {
  const overview = buildNav({ view: "overview", range: "today", source: "all" });
  assert.equal(overview.detail, null);
  assert.equal(overview.params.range, undefined);
  assert.equal(overview.params.source, undefined);
  assert.equal(overview.params.screen, undefined);

  const distro = buildNav({ view: "distro", range: "days7", source: "dsh", dim: "model" });
  assert.equal(distro.detail, "distro");
  assert.equal(distro.params.range, "days7");
  assert.equal(distro.params.source, "dsh");
  assert.equal(distro.params.dim, "model");

  const project = buildNav({ view: "distro", range: "today", source: "all", dim: "project" });
  assert.equal(project.params.dim, undefined);

  const bucket = buildNav({ view: "bucket", range: "today", source: "all", bucket: 10, from: "cache" });
  assert.equal(bucket.detail, "bucket");
  assert.equal(bucket.params.bucket, "10");
  assert.equal(bucket.params.from, "cache");

  const hourly = buildNav({ view: "hourly", range: "days7", source: "codex", bucket: 4, from: "cache" });
  assert.equal(hourly.params.bucket, "4");
  assert.equal(hourly.params.from, undefined);

  const trend = buildNav({ view: "trend", range: "days30", source: "all", day: 5, bucket: 2 });
  assert.equal(trend.params.day, "5");
  assert.equal(trend.params.bucket, undefined);
});

test("parseNav：URL 参数 → 规范状态（range/source/bucket/day/from 白名单）", () => {
  const state = parseNav(
    { detail: "bucket", range: "days7", source: "codex", bucket: "4", from: "hourly" },
    7,
  );
  assert.deepEqual(state, { view: "bucket", range: "days7", source: "codex", bucket: 4, from: "hourly" });
  const legacy = parseNav({ screen: "distro", range: "bogus", source: "bogus" }, 24);
  assert.deepEqual(legacy, { view: "distro", range: "today", source: "all", dim: "project" });
  const trend = parseNav({ detail: "trend", day: "99" }, 24);
  assert.equal(trend.day, 15);
});

test("backNav / backLabel：bucket 按 from 回来源，其余回总览；保留 range/source", () => {
  const base = { view: "bucket" as const, range: "days7" as const, source: "dsh" };
  assert.deepEqual(backNav({ ...base, bucket: 4, from: "hourly" }, 4), { view: "hourly", range: "days7", source: "dsh", bucket: 4 });
  assert.deepEqual(backNav({ ...base, bucket: 4, from: "trend" }, 4), { view: "trend", range: "days7", source: "dsh", day: 4 });
  assert.deepEqual(backNav({ ...base, bucket: 4, from: "cache" }, 4), { view: "cache", range: "days7", source: "dsh" });
  assert.deepEqual(backNav({ ...base, bucket: 4, from: "panel" }, 4), { view: "overview", range: "days7", source: "dsh" });
  assert.deepEqual(backNav({ view: "distro", range: "days30", source: "all" }), { view: "overview", range: "days30", source: "all" });
  assert.equal(backLabel("bucket", "hourly"), "返回三段明细（Esc）");
  assert.equal(backLabel("bucket", "trend"), "返回趋势明细（Esc）");
  assert.equal(backLabel("bucket", "cache"), "返回缓存命中（Esc）");
  assert.equal(backLabel("bucket", "panel"), "返回 Token（Esc）");
  assert.equal(backLabel("cache", undefined), "返回 Token（Esc）");
});

test("parseFrom / trendLinkRange：白名单与 14 天入口范围", () => {
  assert.equal(parseFrom("trend"), "trend");
  assert.equal(parseFrom("evil"), "panel");
  assert.equal(parseFrom(undefined), "panel");
  assert.equal(trendLinkRange("today"), "days7");
  assert.equal(trendLinkRange("days7"), "days7");
  assert.equal(trendLinkRange("days30"), "days30");
});
