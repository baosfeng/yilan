import assert from "node:assert/strict";
import test from "node:test";

import { buildHref, cleanParams, patchParams, routeFromSearch, sameParams, toSearch } from "./router-core.ts";

test("默认 tab=network，空 detail，无参数", () => {
  assert.deepEqual(routeFromSearch(""), { tab: "network", detail: null, params: {} });
  assert.deepEqual(routeFromSearch("?tab=&detail="), { tab: "network", detail: null, params: {} });
});

test("解析 detail 与查询参数：重复键取首次值，保留未知键，tab/detail 不进 params", () => {
  const route = routeFromSearch("?tab=token&detail=cache&range=today&range=7d&source=all&foo=bar&empty=&window=settings");
  assert.equal(route.tab, "token");
  assert.equal(route.detail, "cache");
  assert.deepEqual(route.params, { range: "today", source: "all", foo: "bar", empty: "", window: "settings" });
  assert.equal("tab" in route.params, false);
  assert.equal("detail" in route.params, false);
});

test("未知 tab 与隐藏页签深链原样解析", () => {
  assert.deepEqual(routeFromSearch("?tab=clipboard"), { tab: "clipboard", detail: null, params: {} });
  assert.deepEqual(routeFromSearch("?tab=mystery&x=1"), { tab: "mystery", detail: null, params: { x: "1" } });
});

test("href 生成：顺序 tab → detail → params，undefined 跳过，保留未知参数", () => {
  assert.equal(
    buildHref("token", { detail: "cache", params: { range: "today", source: "all" } }),
    "?tab=token&detail=cache&range=today&source=all",
  );
  assert.equal(buildHref("billing"), "?tab=billing");
  assert.equal(buildHref("token", { detail: null, params: { range: undefined, foo: "bar" } }), "?tab=token&foo=bar");
  assert.equal(buildHref("token", { detail: "cache", params: { tab: "x", detail: "y", range: "7d" } }), "?tab=token&detail=cache&range=7d");
});

test("toSearch / routeFromSearch 往返保留未知参数与顺序", () => {
  const route = routeFromSearch("?tab=token&detail=bucket&range=7d&day=2&foo=bar");
  const search = toSearch(route);
  assert.equal(search, "?tab=token&detail=bucket&range=7d&day=2&foo=bar");
  assert.deepEqual(routeFromSearch(search), route);
});

test("cleanParams 过滤 tab/detail 与 undefined，保留未知键和空字符串", () => {
  assert.deepEqual(cleanParams({ tab: "x", detail: "y", range: "today", foo: "bar", drop: undefined, empty: "" }), {
    range: "today",
    foo: "bar",
    empty: "",
  });
});

test("setParams 纯逻辑：undefined 删除键，其余已有（含未知）键保留，tab/detail 忽略", () => {
  const current = { range: "today", foo: "bar", source: "all" };
  const next = patchParams(current, { source: undefined, bucket: "3", tab: "token", detail: "cache" });
  assert.deepEqual(next, { range: "today", foo: "bar", bucket: "3" });
  assert.deepEqual(current, { range: "today", foo: "bar", source: "all" });
  assert.deepEqual(patchParams({}, { range: undefined, unknown: "kept", empty: "" }), { unknown: "kept", empty: "" });
});

test("sameParams 按键值比较，与键顺序无关", () => {
  assert.equal(sameParams({ a: "1", b: "2" }, { b: "2", a: "1" }), true);
  assert.equal(sameParams({ a: "1" }, { a: "1", b: "2" }), false);
  assert.equal(sameParams({ a: "1" }, { a: "2" }), false);
});
