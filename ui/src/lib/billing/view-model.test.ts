/// 额度域核心流程纯逻辑：路由解析 / 凭据校验 / 空态文案 / 倒计时格式 / 峰值桶。
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  credentialIssue,
  credentialReturnDetail,
  credentialReturnParams,
  detailForKind,
  emptyPresentation,
  normalizeFrom,
  parseProviderDetail,
  pickInstance,
  resolveView,
} from "./view-model.ts";
import { formatTokensCompact, formatUsd, resetLine } from "./format.ts";
import { paceArrow, paceLabel } from "./pace.ts";
import { usagePeakIndex } from "./usage.ts";
import type { BillingSnapshot, InstanceView, UsageBucket } from "./types.ts";

function instance(patch: Partial<InstanceView> & { id: string; kind: string }): InstanceView {
  return {
    id: patch.id,
    kind: patch.kind,
    title: patch.title ?? patch.id,
    symbol: "dot",
    enabled: true,
    configured: true,
    visible: true,
    state: "ok",
    error_kind: null,
    error_text: null,
    last_success_ms: null,
    supports_usage: false,
    supports_series: false,
    range: "24h",
    supported_ranges: ["24h", "7d", "30d"],
    balance: null,
    usage: null,
    ...patch,
  };
}

test("路由：14 个视图映射 + 旧参数兼容", () => {
  assert.deepEqual(resolveView(null, {}), { kind: "main" });
  assert.deepEqual(resolveView(null, { screen: "instances" }), { kind: "instances" });
  assert.deepEqual(resolveView("instances", {}), { kind: "instances" });
  assert.deepEqual(resolveView("ollama", {}), { kind: "ollama" });
  assert.deepEqual(resolveView("empty", {}), { kind: "empty" });
  assert.deepEqual(resolveView("usage-chart", {}), { kind: "usage" });
  assert.deepEqual(resolveView("merged", { kind: "claude" }), { kind: "merged", provider: "claude" });
  const cred = resolveView("credential", { from: "billing--detail-quota-claude", provider: "claude", instance: "claude::work" });
  assert.equal(cred.kind, "credential");
  if (cred.kind === "credential") {
    assert.equal(cred.from, "quota-claude");
    assert.equal(cred.instanceId, "claude::work");
    assert.equal(cred.provider, "claude");
  }
  const legacyCred = resolveView(null, { cred: "claude::backup" });
  assert.equal(legacyCred.kind, "credential");
  const legacyExpand = resolveView(null, { expand: "quota-claude" });
  assert.equal(legacyExpand.kind, "provider");
  assert.deepEqual(resolveView("unknown-view", {}), { kind: "main" });
});

test("路由：每张 provider 卡都有详情（已画原型 8 家 + 通用 quota-<kind>）", () => {
  assert.equal(detailForKind("claude"), "quota-claude");
  assert.equal(detailForKind("cursor"), "quota-cursor");
  assert.equal(detailForKind("deepseek"), "balance-deepseek");
  assert.equal(detailForKind("openrouter"), "key-openrouter");
  assert.equal(detailForKind("open-design"), "error-open-design");
  assert.equal(detailForKind("ollama"), "ollama");
  assert.equal(detailForKind("copilot"), "quota-copilot");
  const parsed = parseProviderDetail("quota-copilot");
  assert.deepEqual(parsed, { kind: "copilot", variant: "quota", viewId: "quota-copilot", anchorPrefix: null });
  assert.deepEqual(parseProviderDetail("balance-deepseek"), {
    kind: "deepseek",
    variant: "balance",
    viewId: "balance-deepseek",
    anchorPrefix: "ds",
  });
  assert.equal(parseProviderDetail("quota-ollama"), null);
});

test("凭据弹层：按上下文返回来源页并保留账号", () => {
  assert.equal(credentialReturnDetail("billing--instances"), "instances");
  assert.equal(credentialReturnDetail("panel--billing"), null);
  assert.equal(credentialReturnDetail("quota-claude"), "quota-claude");
  assert.equal(credentialReturnDetail("panel--billing-merged"), "merged");
  assert.equal(normalizeFrom("panel--billing-expanded"), "ollama");
  const fromQuota = resolveView("credential", { from: "quota-claude", instance: "claude::work", provider: "claude" });
  assert.equal(fromQuota.kind, "credential");
  if (fromQuota.kind === "credential") {
    assert.equal(credentialReturnDetail(fromQuota.from), "quota-claude");
    assert.deepEqual(credentialReturnParams(fromQuota), { instance: "claude::work" });
  }
  const fromMerged = resolveView("credential", { from: "merged", instance: "claude::backup", provider: "claude" });
  if (fromMerged.kind === "credential") {
    assert.equal(credentialReturnDetail(fromMerged.from), "merged");
    assert.deepEqual(credentialReturnParams(fromMerged), { kind: "claude" });
  }
  const fromMain = resolveView("credential", { from: "main", instance: "open-design", provider: "open-design" });
  if (fromMain.kind === "credential") {
    assert.equal(credentialReturnDetail(fromMain.from), null);
    assert.deepEqual(credentialReturnParams(fromMain), {});
  }
});

test("凭据校验：空 / Bearer / 空格 / 过短 / 合法", () => {
  assert.equal(credentialIssue("claude", ""), "请粘贴凭据后再保存");
  assert.match(credentialIssue("open-design", "Bearer abcdefghijkl"), /只认 Cookie/);
  assert.match(credentialIssue("claude", "abc def ghi jkl"), /不能包含空格或换行/);
  assert.match(credentialIssue("claude", "short"), /至少 12 位/);
  assert.equal(credentialIssue("claude", "sk-ant-1234567890"), "");
  assert.equal(credentialIssue("open-design", "__Secure-better-auth.abcdef"), "");
});

test("空态文案：未配置 16 家 / 已配置但全部停用", () => {
  const fresh = Array.from({ length: 16 }, (_, i) =>
    instance({ id: `p${i}`, kind: `p${i}`, configured: false, visible: false, state: "unconfigured" }),
  );
  const snapA = { instances: fresh, aggregate: { window_count: 0 } } as unknown as BillingSnapshot;
  const a = emptyPresentation(snapA);
  assert.equal(a.band, "0 个可见实例 · 16 个未配置 · 0 窗口 · 暂无数据");
  assert.equal(a.title, "还没有配置任何额度来源");
  assert.match(a.hint, /16 个来源等待配置凭据/);
  assert.equal(a.button, "去管理额度来源");
  const disabled = [
    instance({ id: "claude", kind: "claude", enabled: false, visible: false, state: "ok" }),
  ];
  const snapB = { instances: disabled, aggregate: { window_count: 0 } } as unknown as BillingSnapshot;
  const b = emptyPresentation(snapB);
  assert.equal(b.title, "没有可显示的额度来源");
  assert.match(b.hint, /停用/);
  assert.equal(b.button, "去启用来源");
});

test("pickInstance：指定账号 → 可见 → 已配置 → 第一个", () => {
  const list = [
    instance({ id: "claude", kind: "claude", visible: false, configured: true }),
    instance({ id: "claude::work", kind: "claude", visible: true, configured: true }),
    instance({ id: "claude::backup", kind: "claude", visible: true, configured: true }),
  ];
  assert.equal(pickInstance(list, "claude")?.id, "claude::work");
  assert.equal(pickInstance(list, "claude", "claude::backup")?.id, "claude::backup");
  assert.equal(pickInstance(list, "claude", "missing")?.id, "claude::work");
  assert.equal(pickInstance(list, "codex"), null);
});

test("重置倒计时 / 紧凑数值 / 节奏标签", () => {
  const now = Date.UTC(2026, 0, 1, 0, 0, 0);
  const min = 60000;
  assert.equal(resetLine(null, now), "无重置周期");
  assert.equal(resetLine(now - 1, now), "即将重置");
  assert.equal(resetLine(now + 161 * min, now), "2 小时 41 分后重置");
  assert.equal(resetLine(now + (3 * 24 * 60 + 7 * 60) * min, now), "3 天 7 小时后重置");
  assert.equal(resetLine(now + 18 * 24 * 60 * min, now), "18 天后重置");
  assert.equal(resetLine(now + 52 * min, now), "52 分后重置");
  assert.equal(formatTokensCompact(565000), "565K");
  assert.equal(formatTokensCompact(1070000), "1.07M");
  assert.equal(formatTokensCompact(null), "—");
  assert.equal(formatUsd(1.13), "$1.13");
  assert.equal(formatUsd(0.01234), "$0.0123");
  assert.equal(formatUsd(null), "—");
  assert.equal(paceLabel({ state: "ahead" } as never), "↑ 超前");
  assert.equal(paceLabel({ state: "behind" } as never), "↓ 落后");
  assert.equal(paceArrow({ state: "ahead" } as never), "↑");
  assert.equal(paceLabel(null), "");
});

test("usagePeakIndex：只认真实桶值，null 跳过，全 0 返回 null", () => {
  const bucket = (req: number | null): UsageBucket => ({
    from_ms: 0,
    until_ms: 1,
    partial: false,
    metrics: req == null ? null : { request_count: req, usage_usd: null, input_tokens: 0, cached_input_tokens: 0, output_tokens: 0 },
    groups: [],
  });
  assert.equal(usagePeakIndex([bucket(10), bucket(null), bucket(40), bucket(40)]), 2);
  assert.equal(usagePeakIndex([bucket(null), bucket(null)]), null);
  assert.equal(usagePeakIndex([bucket(0), bucket(0)]), null);
  assert.equal(usagePeakIndex([]), null);
});
