/// 多账号合并卡纯函数：同 provider 的多个可见实例按 kind 合并成一组；
/// 窗口按 id 对齐，剩余/已用按账号聚合（有同单位金额明细时按限额加权，否则算术平均）。
/// 不新增命令 / 不改快照字段：输入就是现有 `BillingSnapshot.instances` 的可见子集。
import type { CardTone, InstanceView, WindowView } from "./types";

export interface InstanceGroup {
  /// 合并卡展开态状态键：`group:<kind>`（与默认实例 id `<kind>` 不冲突）。
  key: string;
  kind: string;
  instances: InstanceView[];
  merged: boolean;
}

export interface MergedWindow extends WindowView {
  /// 组内全部账号数。
  accounts: number;
  /// 实际给出有限 remaining 的账号数。
  contributors: number;
  /// 组内该窗口的最低剩余（有数值才有）；用于「最低」提示。
  worst_remaining: number | null;
  /// 参与聚合的数值窗口与对应权重（供 `mergedPace` 计算加权均匀线）。
  sources: WindowView[];
  weights: number[];
}

export interface MergedBalance {
  /// 所有余额型账号币种一致时才有；否则看各账号明细。
  currency: string | null;
  /// 同币种时：每个账号取 `included.remaining ?? purchased` 求和；否则 null。
  remaining: number | null;
  contributors: number;
  accounts: number;
}

/// 可见实例按 kind 分组（保持首次出现的顺序）。同 kind 多个实例 → 一张合并卡。
export function groupInstances(instances: InstanceView[]): InstanceGroup[] {
  const groups: InstanceGroup[] = [];
  const index = new Map<string, InstanceGroup>();
  for (const instance of instances) {
    const existing = index.get(instance.kind);
    if (existing) {
      existing.instances.push(instance);
      existing.merged = existing.instances.length > 1;
    } else {
      const group: InstanceGroup = {
        key: `group:${instance.kind}`,
        kind: instance.kind,
        instances: [instance],
        merged: false,
      };
      index.set(instance.kind, group);
      groups.push(group);
    }
  }
  return groups;
}

function finiteFraction(value: number | null | undefined): value is number {
  return value != null && Number.isFinite(value) && value >= 0 && value <= 1;
}

function canWeight(w: WindowView): boolean {
  return (
    finiteFraction(w.remaining) &&
    w.used != null &&
    Number.isFinite(w.used) &&
    w.limit != null &&
    Number.isFinite(w.limit) &&
    w.limit > 0 &&
    w.unit != null
  );
}

/// 合并同 id 的窗口；不修改输入。
export function mergeWindows(instances: InstanceView[], _nowMs?: number): MergedWindow[] {
  const order: string[] = [];
  const buckets = new Map<string, { title: string; windows: WindowView[] }>();
  for (const instance of instances) {
    for (const window of instance.balance?.windows ?? []) {
      let bucket = buckets.get(window.id);
      if (!bucket) {
        bucket = { title: window.title, windows: [] };
        buckets.set(window.id, bucket);
        order.push(window.id);
      }
      bucket.windows.push(window);
    }
  }
  return order.map((id) => mergeWindow(id, buckets.get(id)!.title, buckets.get(id)!.windows, instances.length));
}

function mergeWindow(id: string, title: string, windows: WindowView[], accounts: number): MergedWindow {
  const numeric = windows.filter((w) => finiteFraction(w.remaining));
  const contributors = numeric.length;
  let remaining: number | null = null;
  let used: number | null = null;
  let limit: number | null = null;
  let unit: string | null = null;
  let weights: number[] = numeric.map(() => 1);

  if (contributors > 0) {
    const weighted = numeric.every(canWeight) && new Set(numeric.map((w) => w.unit)).size === 1;
    if (weighted) {
      const totalLimit = numeric.reduce((sum, w) => sum + (w.limit as number), 0);
      const totalUsed = numeric.reduce((sum, w) => sum + (w.used as number), 0);
      remaining = Math.min(1, Math.max(0, (totalLimit - totalUsed) / totalLimit));
      used = totalUsed;
      limit = totalLimit;
      unit = numeric[0].unit;
      weights = numeric.map((w) => w.limit as number);
    } else {
      remaining = numeric.reduce((sum, w) => sum + (w.remaining as number), 0) / contributors;
    }
  }

  const worst = contributors > 0 ? Math.min(...numeric.map((w) => w.remaining as number)) : null;
  const badge = windows.map((w) => w.badge).find((value): value is string => !!value) ?? null;
  const resets = windows.map((w) => w.resets_at_ms).filter((value): value is number => value != null && Number.isFinite(value));
  const resets_at_ms = resets.length > 0 ? Math.min(...resets) : null;
  const duration_secs = windows.find((w) => w.duration_secs != null)?.duration_secs ?? null;
  const window_kind = windows.find((w) => w.window_kind != null)?.window_kind ?? null;
  return {
    id,
    title,
    remaining,
    used,
    limit,
    unit,
    resets_at_ms,
    window_kind,
    duration_secs,
    cycle_id: null,
    badge,
    level: levelOfMerged(remaining),
    accounts,
    contributors,
    worst_remaining: worst,
    sources: numeric,
    weights,
  };
}

function levelOfMerged(remaining: number | null): string {
  if (remaining == null) return "unavailable";
  if (remaining < 0.2) return "danger";
  if (remaining < 0.5) return "warn";
  return "normal";
}

/// 单实例灯（原 `types.ts` 的 `cardTone`，移到无运行时导入的纯模块，供 node 单测直接加载）。
/// 口径不变：用尽 > 危险 > 偏低 > 正常；没有任何可得的窗口 → 不可得（灰）。
export function toneOfInstance(instance: InstanceView): CardTone {
  if (instance.state === "unconfigured") return "unavailable";
  const balance = instance.balance;
  if (!balance) return "unavailable";
  let min: number | null = null;
  let exhausted = false;
  for (const w of balance.windows) {
    if (w.badge && /已限流|rate-limited/i.test(w.badge)) exhausted = true;
    if (w.remaining == null || !Number.isFinite(w.remaining)) continue;
    if (w.remaining <= 0) exhausted = true;
    min = min == null ? w.remaining : Math.min(min, w.remaining);
  }
  if (exhausted) return "exhausted";
  if (min == null) {
    const amount = balance.included?.remaining ?? balance.purchased;
    return amount == null ? "unavailable" : "normal";
  }
  if (min < 0.2) return "danger";
  if (min < 0.5) return "warn";
  return "normal";
}

/// 合并卡的灯：取组内最严重的档；全部不可得才是 unavailable；有数据时 normal 盖过 unavailable。
export function mergedTone(instances: InstanceView[]): CardTone {
  const rank: Record<CardTone, number> = { unavailable: 0, normal: 1, warn: 2, danger: 3, exhausted: 4 };
  let tone: CardTone = "unavailable";
  for (const instance of instances) {
    const candidate = toneOfInstance(instance);
    if (rank[candidate] > rank[tone]) tone = candidate;
  }
  return tone;
}

/// 余额型（没有窗口的）provider 的多账号合计：只在同币种时求和，混币种返回 null 不硬加。
export function mergeBalances(instances: InstanceView[]): MergedBalance {
  const withBalance = instances.filter((instance) => {
    const balance = instance.balance;
    return balance != null && (balance.included != null || balance.purchased != null);
  });
  const currencies = new Set(withBalance.map((instance) => instance.balance!.currency));
  if (withBalance.length === 0 || currencies.size !== 1) {
    return { currency: null, remaining: null, contributors: withBalance.length, accounts: instances.length };
  }
  const currency = [...currencies][0];
  let remaining = 0;
  for (const instance of withBalance) {
    const balance = instance.balance!;
    remaining += balance.included?.remaining ?? balance.purchased ?? 0;
  }
  return { currency, remaining, contributors: withBalance.length, accounts: instances.length };
}
