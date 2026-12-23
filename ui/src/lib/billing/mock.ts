/// 额度页 DEV mock：浏览器打开 ?tab=billing 即走这里，11 条命令全部在内存里生效。
/// 场景由 URL 决定：默认混合态 / ?case=fresh 全未配置 / ?case=error 失败态 / ?case=merge 多账号合并卡。
import type { AlertPrefs, Aggregate, BillingSnapshot, InstanceView } from "./types";
import { freshRecords, errorRecords, healthyBalanceFor, mixedRecords, type MockRecord } from "./mock-data";
import { providerMeta } from "./providers";

const params = typeof location !== "undefined" ? new URLSearchParams(location.search) : new URLSearchParams();
/// 深链 detail=empty 走未配置场景（原型空态），其余默认混合场景。
const scenario = params.get("case") ?? (params.get("detail") === "empty" ? "empty" : "mixed");

function initialRecords(): MockRecord[] {
  if (scenario === "fresh" || scenario === "empty") return freshRecords();
  if (scenario === "error") return errorRecords();
  if (scenario === "merge") {
    const all = mixedRecords();
    const ids = ["claude", "claude::work", "copilot", "zai", "zai::team", "grok"];
    return ids.map((id) => all.find((record) => record.id === id)).filter((record): record is MockRecord => record != null);
  }
  return mixedRecords();
}

let records: MockRecord[] = initialRecords();
let prefs: AlertPrefs = {
  exhausted: true,
  low: true,
  recovered: true,
  recovery: false,
  recovery_min_percent: 10,
};
let generated = Date.now();

function find(instanceId: string): MockRecord | undefined {
  return records.find((rec) => rec.id === instanceId);
}

/// 未配置实例的 balance 一律不外露（契约：未配置不给空图表，也不给假 0）。
function toView(rec: MockRecord): InstanceView {
  const base = {
    id: rec.id,
    kind: rec.kind,
    title: rec.title,
    symbol: rec.symbol,
    enabled: rec.enabled,
    configured: rec.configured,
    visible: rec.configured && rec.enabled,
    supports_usage: rec.supportsUsage,
    supports_series: rec.supportsSeries,
    range: rec.range,
    supported_ranges: ["24h", "7d", "30d"],
  };
  if (!rec.configured) {
    return {
      ...base,
      state: "unconfigured",
      error_kind: null,
      error_text: null,
      last_success_ms: null,
      balance: null,
      usage: null,
    };
  }
  const state = rec.errorText ? (rec.balance ? "stale" : "error") : "ok";
  return {
    ...base,
    state,
    error_kind: rec.errorKind,
    error_text: rec.errorText,
    last_success_ms: rec.lastSuccessMs,
    balance: rec.balance,
    usage: rec.usageByRange[rec.range] ?? null,
  };
}

/// 只看可见实例（configured && enabled）的窗口；None 不参与分档。
function aggregateOf(views: InstanceView[]): Aggregate {
  const visible = views.filter((v) => v.visible);
  let windowCount = 0;
  let unavailable = 0;
  let low = 0;
  let danger = 0;
  let exhausted = 0;
  let min: number | null = null;
  let minId: string | null = null;
  let nextReset: number | null = null;
  for (const view of visible) {
    for (const w of view.balance?.windows ?? []) {
      windowCount += 1;
      if (w.resets_at_ms != null) nextReset = nextReset == null ? w.resets_at_ms : Math.min(nextReset, w.resets_at_ms);
      if (w.remaining == null) {
        unavailable += 1;
        continue;
      }
      /// 计数口径按契约字面：<50% 偏低、<20% 危险、==0 或带限流角标为用尽（各档独立计，含更严重档）。
      if (w.remaining < 0.5) low += 1;
      if (w.remaining < 0.2) danger += 1;
      if (w.remaining <= 0 || (w.badge && /已限流/.test(w.badge))) exhausted += 1;
      if (min == null || w.remaining < min) {
        min = w.remaining;
        minId = view.id;
      }
    }
  }
  return {
    instance_count: views.length,
    visible_count: visible.length,
    window_count: windowCount,
    unavailable_count: unavailable,
    low_count: low,
    danger_count: danger,
    exhausted_count: exhausted,
    min_remaining: min,
    min_instance_id: minId,
    next_reset_ms: nextReset,
  };
}

function snapshot(): BillingSnapshot {
  const views = records.map(toView);
  return {
    generated_ms: generated,
    paused: false,
    retry_after_ms: null,
    instances: views,
    aggregate: aggregateOf(views),
  };
}

function latency(ms = 110): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export const mockBilling = {
  billing_snapshot(): BillingSnapshot {
    return snapshot();
  },

  async billing_refresh(_force = true): Promise<BillingSnapshot> {
    await latency(220);
    generated = Date.now();
    for (const rec of records) {
      if (rec.configured && !rec.errorText) rec.lastSuccessMs = generated;
    }
    return snapshot();
  },

  async billing_set_enabled(instanceId: string, enabled: boolean): Promise<BillingSnapshot> {
    await latency();
    const rec = find(instanceId);
    if (rec) rec.enabled = enabled;
    return snapshot();
  },

  /// 明文凭据在 mock 里也不落地：只把实例标记成已配置，绝不保存 / 回显。
  async billing_save_credential(instanceId: string, _credential: string): Promise<BillingSnapshot> {
    await latency(260);
    const rec = find(instanceId);
    if (rec) {
      rec.configured = true;
      rec.errorKind = null;
      rec.errorText = null;
      rec.balance = rec.balance ?? healthyBalanceFor(rec.id);
      rec.lastSuccessMs = Date.now();
    }
    generated = Date.now();
    return snapshot();
  },

  async billing_clear_credential(instanceId: string): Promise<BillingSnapshot> {
    await latency();
    const rec = find(instanceId);
    if (rec) {
      rec.configured = false;
      rec.errorKind = null;
      rec.errorText = null;
      rec.lastSuccessMs = null;
    }
    return snapshot();
  },

  async billing_set_range(instanceId: string, range: string): Promise<BillingSnapshot> {
    await latency(160);
    const rec = find(instanceId);
    if (rec) rec.range = range as MockRecord["range"];
    return snapshot();
  },

  async billing_add_instance(kindId: string, slug: string, title?: string): Promise<BillingSnapshot> {
    await latency(180);
    const id = slug ? `${kindId}::${slug}` : kindId;
    if (!find(id)) {
      const meta = providerMeta(kindId);
      records = [
        ...records,
        {
          id,
          kind: kindId,
          title: title?.trim() || (slug ? `${meta.name} · ${slug}` : meta.name),
          symbol: meta.symbol,
          enabled: true,
          configured: false,
          supportsUsage: meta.supportsUsage,
          supportsSeries: meta.supportsUsage,
          range: "24h",
          balance: null,
          usageByRange: {},
          errorKind: null,
          errorText: null,
          lastSuccessMs: null,
        },
      ];
    }
    return snapshot();
  },

  async billing_remove_instance(instanceId: string): Promise<BillingSnapshot> {
    await latency(150);
    records = records.filter((rec) => rec.id !== instanceId);
    return snapshot();
  },

  async billing_rename_instance(instanceId: string, title: string): Promise<BillingSnapshot> {
    await latency(120);
    const rec = find(instanceId);
    if (rec && title.trim()) rec.title = title.trim();
    return snapshot();
  },

  billing_alert_prefs(): AlertPrefs {
    return { ...prefs };
  },

  async billing_set_alert_prefs(patch: Partial<AlertPrefs>): Promise<AlertPrefs> {
    await latency(90);
    prefs = { ...prefs, ...patch };
    return { ...prefs };
  },
};
