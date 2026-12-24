import assert from "node:assert/strict";
import test from "node:test";
import { searchSettings } from "./search.ts";
import { ITEMS, SECTIONS, visibleSections } from "./catalog.ts";

const find = (query: string, limit = 10) => searchSettings(ITEMS, query, limit);

test("空查询不返回结果", () => {
  assert.deepEqual(find(""), []);
  assert.deepEqual(find("   "), []);
});

test("按设置项名称过滤：保留 → 剪贴板保留天数", () => {
  const hits = find("保留");
  assert.ok(hits.length >= 1);
  assert.equal(hits[0].label, "保留天数");
  assert.equal(hits[0].section, "clipboard");
});

test("分类名也能搜到该页的行，且排在标题命中之后", () => {
  const hits = find("额度");
  assert.ok(hits.some((hit) => hit.section === "providers"));
  assert.equal(hits[0].label, "额度用尽提醒");
  assert.ok(hits[0].rank <= hits[hits.length - 1].rank);
});

test("同义词命中（深色 → 主题）", () => {
  const hits = find("深色");
  assert.equal(hits[0].label, "主题");
});

test("limit 生效", () => {
  assert.ok(find("a", 3).length <= 3);
});

test("11 分类齐全，互传在表里但不进侧栏", () => {
  assert.equal(SECTIONS.length, 11);
  assert.ok(SECTIONS.some((section) => section.id === "transfer" && section.hidden));
  assert.equal(visibleSections().length, 10);
});

test("设置项全部登记，每条都归属一个分类", () => {
  // M16.4：主分支新增进程网络 / 菜单栏 / sparkline / 告警等搜索项，本分支新增置顶项位置 / 面板最后位置 2 条。
  assert.equal(ITEMS.length, 96);
  for (const item of ITEMS) assert.ok(SECTIONS.some((section) => section.id === item.section));
});

test("Token / 系统 / 权限三页已从空态转 P0，不再带 pending", () => {
  for (const id of ["token", "system", "permissions"] as const) {
    const section = SECTIONS.find((item) => item.id === id);
    assert.ok(section, `${id} 应在目录里`);
    assert.equal(section?.phase, "P0");
    assert.equal(section?.pending, undefined);
  }
});

test("三页新增搜索锚点能命中真实页面行", () => {
  const has = (query: string, section: string, key: string) =>
    assert.ok(
      find(query).some((item) => item.section === section && item.key === key),
      `${query} 应命中 ${section}/${key}`,
    );
  has("重建索引", "token", "tokenRebuild");
  has("定价快照", "token", "tokenPricing");
  has("立即刷新", "token", "tokenPricing");
  has("解压", "token", "decompressor");
  has("采样周期", "system", "sampleInterval");
  has("传感器历史", "system", "sensorHistoryEnabled");
  // 「屏幕录制」「开机自启」在截图 / 通用页也有同名行：权限页必须同时可命中。
  has("屏幕录制", "permissions", "permission-screen_recording");
  has("开机自启", "permissions", "permission-autostart");
  has("菜单栏密度", "general", "menubarDensity");
  has("菜单栏布局", "general", "menubarLayout");
  has("快捷模板", "general", "menubarTemplate");
  has("菜单栏标签档", "general", "menubarLabelStyle");
  has("逐项自定义前缀", "general", "menubarCustomLabels");
  has("菜单栏显示 CPU", "general", "menubarShowsCPU");
  assert.ok(
    !ITEMS.some((item) => item.section === "system" && item.key === "menubarShowsCPU"),
    "系统页不再保留菜单栏显示 CPU 行",
  );
  has("面板分页顺序", "general", "panelTabs");
  has("数值单位", "general", "numberUnit");
  has("进程网络", "system", "processNetEnabled");
  has("进程网络采样间隔", "system", "processNetInterval");
});

test("剪贴板面板位置 / 高度锚点能命中真实页面行", () => {
  const hit = (query: string, key: string) =>
    assert.ok(
      find(query).some((item) => item.section === "clipboard" && item.key === key),
      `${query} 应命中 clipboard/${key}`,
    );
  hit("面板位置", "clipPanelPosition");
  hit("面板高度", "clipPanelHeight");
  hit("紧凑", "clipPanelHeight");
  hit("activeWindow", "clipPanelPosition");
});

test("关于页更新项指向真实检查更新入口，不再出现自动安装", () => {
  const hits = find("检查更新");
  assert.equal(hits[0]?.section, "about");
  assert.match(hits[0]?.label ?? "", /检查更新/);
  assert.doesNotMatch(hits[0]?.label ?? "", /未接入/);
  assert.equal(find("自动安装").length, 0);
});
