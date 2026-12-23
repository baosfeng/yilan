/// 额度页 DEV mock 数据：16 家 provider × 多实例，覆盖正常 / 偏低 / 用尽 / 未配置 / 失败五态。
/// 数据形状严格按 docs/12-M5契约.md；不可得用 null 表达（不补 0）。
import type { BillingRange, UsageBucket, UsageGroup, UsageTotals, UsageView, WindowView } from "./types";

const HOUR = 3600000;
const DAY = 86400000;

export const NOW = Date.now();

function noise(offset: number, salt: number): number {
  let h = (Math.imul(offset + 1, 2654435761) + Math.imul(salt + 7, 40503)) >>> 0;
  h ^= h >>> 13;
  h = Math.imul(h, 1274126177) >>> 0;
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

function windowOf(
  id: string,
  title: string,
  remaining: number | null,
  resetsInMs: number | null,
  opts: {
    used?: number | null;
    limit?: number | null;
    unit?: string | null;
    kind?: string;
    duration?: number;
    badge?: string | null;
  } = {},
): WindowView {
  const level =
    remaining == null
      ? "unavailable"
      : remaining <= 0 || opts.badge === "已限流"
        ? "danger"
        : remaining < 0.2
          ? "danger"
          : remaining < 0.5
            ? "warn"
            : "normal";
  return {
    id,
    title,
    remaining,
    used: opts.used ?? null,
    limit: opts.limit ?? null,
    unit: opts.unit ?? null,
    resets_at_ms: resetsInMs == null ? null : NOW + resetsInMs,
    window_kind: opts.kind ?? null,
    duration_secs: opts.duration ?? null,
    cycle_id: remaining == null ? null : `${opts.kind ?? "custom"}@${Math.floor(NOW / 1000)}`,
    badge: opts.badge ?? null,
    level,
  };
}

export interface MockRecord {
  id: string;
  kind: string;
  title: string;
  symbol: string;
  enabled: boolean;
  configured: boolean;
  supportsUsage: boolean;
  supportsSeries: boolean;
  range: BillingRange;
  balance: {
    currency: string;
    included: { remaining: number; allowance: number; period: { start_ms: number; end_ms: number } } | null;
    purchased: number | null;
    windows: WindowView[];
  } | null;
  usageByRange: Partial<Record<BillingRange, UsageView>>;
  errorKind: string | null;
  errorText: string | null;
  lastSuccessMs: number | null;
}

function usageTotals(requests: number, input: number, output: number, cached: number, usd: number): UsageTotals {
  return {
    request_count: requests,
    usage_usd: usd,
    input_tokens: input,
    cached_input_tokens: cached,
    output_tokens: output,
  };
}

const MODELS = ["glm-5.3-flash", "qwen3-coder:480b", "gpt-oss:120b"];

/// Ollama 用量：24 小时按小时、7/30 天按天；无请求的桶是真实的 0（折线落基线），不是缺失。
function ollamaUsage(range: BillingRange): UsageView {
  const hourCount = range === "24h" ? 24 : range === "7d" ? 7 : 30;
  const span = range === "24h" ? HOUR : DAY;
  const from = range === "24h" ? NOW - 23 * HOUR : NOW - (hourCount - 1) * DAY;
  const buckets: UsageBucket[] = [];
  let requests = 0;
  let input = 0;
  let output = 0;
  let cached = 0;
  let usd = 0;
  const groupMap: Record<string, { requests: number; usd: number; input: number; cached: number; output: number }> = {};
  /// 7d / 30d 留出无数据桶（metrics=null）：折线在此断开，不补 0（与 billing--usage-chart 原型一致）。
  const gapIndices: Record<BillingRange, number[]> = { "24h": [], "7d": [2], "30d": [4, 5, 17, 18] };
  for (let i = 0; i < hourCount; i++) {
    const n = noise(i, range === "24h" ? 3 : 11);
    /// 24h 里工作时段有量、凌晨为 0；7/30 天随机留低量天。
    const hourOfDay = new Date(from + i * span).getHours();
    const silent = range === "24h" ? hourOfDay < 7 || hourOfDay > 23 : n < 0.16;
    /// 缺口桶恒为 null（无论噪声），保证 7d / 30d 能演示断线。
    if (gapIndices[range].includes(i)) {
      buckets.push({
        from_ms: from + i * span,
        until_ms: from + (i + 1) * span,
        partial: false,
        metrics: null,
        groups: [],
      });
      continue;
    }
    if (silent) {
      buckets.push({
        from_ms: from + i * span,
        until_ms: from + (i + 1) * span,
        partial: false,
        metrics: usageTotals(0, 0, 0, 0, 0),
        groups: [],
      });
      continue;
    }
    const req = Math.round(40 + n * 380);
    const reqIn = Math.round(req * (520 + n * 900));
    const reqOut = Math.round(reqIn * (0.18 + n * 0.22));
    const reqCached = Math.round(reqIn * 1.9);
    const reqUsd = Math.round((reqIn * 0.0000009 + reqOut * 0.0000028) * 1e5) / 1e5;
    const share = 0.62;
    const groups: UsageGroup[] = MODELS.map((label, index) => {
      const part = index === 0 ? share : index === 1 ? 0.26 : 0.12;
      const r = Math.max(0, Math.round(req * part));
      groupMap[label] ??= { requests: 0, usd: 0, input: 0, cached: 0, output: 0 };
      groupMap[label].requests += r;
      groupMap[label].usd += reqUsd * part;
      groupMap[label].input += reqIn * part;
      groupMap[label].cached += reqCached * part;
      groupMap[label].output += reqOut * part;
      return {
        id: label,
        label,
        request_count: r,
        usage_usd: Math.round(reqUsd * part * 1e5) / 1e5,
        input_tokens: Math.round(reqIn * part),
        cached_input_tokens: Math.round(reqCached * part),
        output_tokens: Math.round(reqOut * part),
      };
    });
    buckets.push({
      from_ms: from + i * span,
      until_ms: from + (i + 1) * span,
      partial: false,
      metrics: usageTotals(req, reqIn, reqOut, reqCached, reqUsd),
      groups,
    });
    requests += req;
    input += reqIn;
    output += reqOut;
    cached += reqCached;
    usd += reqUsd;
  }
  const groups: UsageGroup[] = MODELS.map((label) => {
    const g = groupMap[label] ?? { requests: 0, usd: 0, input: 0, cached: 0, output: 0 };
    return {
      id: label,
      label,
      request_count: g.requests,
      usage_usd: Math.round(g.usd * 1e5) / 1e5,
      input_tokens: Math.round(g.input),
      cached_input_tokens: Math.round(g.cached),
      output_tokens: Math.round(g.output),
    };
  }).sort((a, b) => b.request_count - a.request_count);
  return {
    range,
    granularity: range === "24h" ? "hour" : "day",
    from_ms: from,
    until_ms: NOW,
    totals: usageTotals(requests, input, output, cached, Math.round(usd * 1e5) / 1e5),
    buckets,
    groups,
  };
}

const OLLAMA_USAGE: Record<BillingRange, UsageView> = {
  "24h": ollamaUsage("24h"),
  "7d": ollamaUsage("7d"),
  "30d": ollamaUsage("30d"),
};

function record(rec: MockRecord): MockRecord {
  return rec;
}

/// 默认场景：9 家全配置 + 2 个命名实例，覆盖正常 / 偏低 / 用尽 / 失败。
export function mixedRecords(): MockRecord[] {
  return [
    record({
      id: "claude",
      kind: "claude",
      title: "Claude",
      symbol: "sparkles",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("five_hour", "5 小时", 0.624, 2 * HOUR + 41 * 60000, { kind: "session", duration: 18000 }),
          windowOf("seven_day", "每周", 0.41, 3 * DAY + 7 * HOUR, { kind: "weekly", duration: 604800 }),
          windowOf("seven_day_sonnet", "每周 Sonnet", 0.78, 3 * DAY + 7 * HOUR, { kind: "weekly", duration: 604800 }),
          windowOf("seven_day_opus", "每周 Opus", 0.037, 3 * DAY + 7 * HOUR, { kind: "weekly", duration: 604800 }),
          windowOf("extra_usage", "额外用量", 0.55, 18 * DAY, { used: 45, limit: 100, unit: "currency", kind: "monthly", duration: 2592000 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 42 * 1000,
    }),
    record({
      id: "codex",
      kind: "codex",
      title: "Codex",
      symbol: "terminal.fill",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("primary", "5 小时", 0.87, 1 * HOUR + 52 * 60000, { kind: "session", duration: 18000 }),
          windowOf("secondary", "每周", 0.64, 2 * DAY + 4 * HOUR, { kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 41 * 1000,
    }),
    record({
      id: "cursor",
      kind: "cursor",
      title: "Cursor",
      symbol: "cursorarrow.rays",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("plan", "本月", 0, 12 * DAY, {
            used: 200,
            limit: 200,
            unit: "currency",
            kind: "monthly",
            duration: 2592000,
            badge: "已限流",
          }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 39 * 1000,
    }),
    record({
      id: "deepseek",
      kind: "deepseek",
      title: "DeepSeek",
      symbol: "brain.head.profile",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: { currency: "CNY", included: null, purchased: 86.42, windows: [] },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 38 * 1000,
    }),
    record({
      id: "moonshot",
      kind: "moonshot",
      title: "Moonshot / Kimi",
      symbol: "moon.stars",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: { currency: "CNY", included: null, purchased: 12.3, windows: [] },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 36 * 1000,
    }),
    record({
      id: "openrouter",
      kind: "openrouter",
      title: "OpenRouter",
      symbol: "arrow.triangle.branch",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [windowOf("key", "Key 额度", 0.342, null, { used: 6.58, limit: 10, unit: "currency" })],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 35 * 1000,
    }),
    record({
      id: "ollama",
      kind: "ollama",
      title: "Ollama",
      symbol: "cloud",
      enabled: true,
      configured: true,
      supportsUsage: true,
      supportsSeries: true,
      range: "24h",
      balance: {
        currency: "USD",
        included: { remaining: 42.5, allowance: 50, period: { start_ms: NOW - 12 * DAY, end_ms: NOW + 18 * DAY } },
        purchased: 12.75,
        windows: [
          windowOf("included", "每月", 0.85, 18 * DAY, { used: 7.5, limit: 50, unit: "currency", kind: "monthly", duration: 2592000 }),
          windowOf("session", "5 小时", 0.92, 1 * HOUR + 8 * 60000, { kind: "session", duration: 18000 }),
          windowOf("weekly", "每周", 0.55, 4 * DAY + 2 * HOUR, { kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: OLLAMA_USAGE,
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 31 * 1000,
    }),
    record({
      id: "open-design",
      kind: "open-design",
      title: "Open Design",
      symbol: "paintpalette",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: null,
      usageByRange: {},
      errorKind: "unauthorized",
      errorText: "凭据无效或已过期，请重新填写",
      lastSuccessMs: null,
    }),
    record({
      id: "opencode-go",
      kind: "opencode-go",
      title: "OpenCode Go",
      symbol: "terminal",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("window:rolling", "5 小时", 0.18, 3 * HOUR + 12 * 60000, { kind: "session", duration: 18000 }),
          windowOf("window:weekly", "每周", 0.55, 5 * DAY, { kind: "weekly", duration: 604800 }),
          windowOf("window:monthly", "每月", 0.71, 21 * DAY, { kind: "monthly", duration: 2592000 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 28 * 1000,
    }),
    // ── M13.10 追加 4 家（数值取响应的真实形状，凭据均为合成）──
    record({
      id: "copilot",
      kind: "copilot",
      title: "GitHub Copilot",
      symbol: "copilot",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("copilot-premium", "Credits", 0.62, 12 * DAY, { used: 38, limit: 100, unit: "credits", kind: "monthly", duration: 2592000 }),
          windowOf("copilot-completions", "Completions", 0.84, 12 * DAY, { used: 16, limit: 100, unit: "credits", kind: "monthly", duration: 2592000 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 25 * 1000,
    }),
    record({
      id: "gemini",
      kind: "gemini",
      title: "Gemini (Antigravity)",
      symbol: "gemini",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("gemini-5h", "Gemini 5 小时", 0.73, 2 * HOUR, { kind: "session", duration: 18000 }),
          windowOf("gemini-weekly", "Gemini 每周", 0.58, 4 * DAY, { kind: "weekly", duration: 604800 }),
          windowOf("gemini-argon-wtu-weekly", "Argon 每周", 0.9, 5 * DAY, { kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 24 * 1000,
    }),
    record({
      id: "zai",
      kind: "zai",
      title: "Z.ai",
      symbol: "zai",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("zai-session", "5 小时", 0.55, 3 * HOUR, { kind: "session", duration: 18000 }),
          windowOf("zai-weekly", "每周", 0.81, 5 * DAY, { kind: "weekly", duration: 604800 }),
          windowOf("zai-web-search", "Web 搜索", 1, 20 * DAY, { used: 0, limit: 1000, unit: "count", kind: "monthly", duration: 2592000 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 23 * 1000,
    }),
    record({
      id: "grok",
      kind: "grok",
      title: "Grok",
      symbol: "grok",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("grok-weekly", "每周", 0.34, 3 * DAY, { used: 66, limit: 100, unit: "credits", kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 22 * 1000,
    }),
    // ── M16.4 追加 3 家（数值取 OpenUsage 单测响应形状，凭据均为合成）──
    record({
      id: "amp",
      kind: "amp",
      title: "Amp",
      symbol: "amp",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: 57.45,
        windows: [
          windowOf("amp-agent", "Agent Usage", 0.999, 21 * DAY, { used: 0.02, limit: 20, unit: "currency", kind: "monthly", duration: 2592000 }),
          windowOf("amp-orb-hours", "Orb Hours", 737.6 / 750, 21 * DAY, { used: 12.4, limit: 750, unit: "count", kind: "monthly", duration: 2592000 }),
          windowOf("amp-free", "Amp Free", 0.61, null),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 19 * 1000,
    }),
    record({
      id: "devin",
      kind: "devin",
      title: "Devin",
      symbol: "devin",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: 964.22,
        windows: [
          windowOf("devin-daily", "每日", 1, 18 * HOUR, { kind: "daily", duration: 86400 }),
          windowOf("devin-weekly", "每周", 0.4, 5 * DAY, { kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 18 * 1000,
    }),
    record({
      id: "muse",
      kind: "muse",
      title: "Muse Code",
      symbol: "muse",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("muse-session", "5 小时", 0.58, 4 * HOUR, { kind: "session", duration: 18000 }),
          windowOf("muse-weekly", "每周", 0.82, 6 * DAY, { kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 17 * 1000,
    }),
    record({
      id: "claude::work",
      kind: "claude",
      title: "Claude · 工作号",
      symbol: "sparkles",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("five_hour", "5 小时", 1, 4 * HOUR, { kind: "session", duration: 18000 }),
          windowOf("seven_day", "每周", 0.88, 6 * DAY, { kind: "weekly", duration: 604800 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 33 * 1000,
    }),
    record({
      id: "claude::backup",
      kind: "claude",
      title: "Claude · 备用号",
      symbol: "sparkles",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      /// 异常账号：凭据过期且无旧数据（合并卡里显示异常与更新凭据入口）。
      balance: null,
      usageByRange: {},
      errorKind: "unauthorized",
      errorText: "凭据已过期（401），请更新 access token",
      lastSuccessMs: NOW - 41 * 60000,
    }),
    record({
      id: "deepseek::work",
      kind: "deepseek",
      title: "DeepSeek · 公司",
      symbol: "brain.head.profile",
      enabled: true,
      configured: false,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      /// 从未配置过：不给假 0 余额，配置后由 healthyBalanceFor 补健康数据。
      balance: null,
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: null,
    }),
    record({
      id: "zai::team",
      kind: "zai",
      title: "Z.ai · 团队号",
      symbol: "zai",
      enabled: true,
      configured: true,
      supportsUsage: false,
      supportsSeries: false,
      range: "24h",
      balance: {
        currency: "USD",
        included: null,
        purchased: null,
        windows: [
          windowOf("zai-session", "5 小时", 0.25, 2 * HOUR, { kind: "session", duration: 18000 }),
          windowOf("zai-weekly", "每周", 0.58, 4 * DAY, { kind: "weekly", duration: 604800 }),
          windowOf("zai-web-search", "Web 搜索", 0.6, 20 * DAY, { used: 400, limit: 1000, unit: "count", kind: "monthly", duration: 2592000 }),
        ],
      },
      usageByRange: {},
      errorKind: null,
      errorText: null,
      lastSuccessMs: NOW - 21 * 1000,
    }),
  ];
}

/// 空态场景：16 家基础 provider 全部未配置（验收 4 的「还没有配置任何额度来源」）。
export function freshRecords(): MockRecord[] {
  return mixedRecords().filter((rec) => !rec.id.includes("::")).map((rec) => ({
    ...rec,
    configured: false,
    balance: rec.balance,
    usageByRange: {},
    errorKind: null,
    errorText: null,
    lastSuccessMs: null,
  }));
}

/// 失败场景：stale（有旧数据但本次失败）与 error（从未成功）两种都有。
export function errorRecords(): MockRecord[] {
  const all = mixedRecords();
  const pick = (id: string) => all.find((r) => r.id === id)!;
  const claude = { ...pick("claude") };
  claude.errorKind = "rate_limited";
  claude.errorText = "请求过于频繁，已暂停 42 秒后重试";
  claude.lastSuccessMs = NOW - 11 * 60000;
  const openDesign = { ...pick("open-design") };
  const opencode = { ...pick("opencode-go") };
  opencode.errorKind = "transport";
  opencode.errorText = "连不上 opencode.ai，请检查网络或代理";
  opencode.balance = null;
  opencode.lastSuccessMs = null;
  const ollama = { ...pick("ollama") };
  return [claude, openDesign, opencode, ollama];
}

/// 凭据补齐后可用的「健康数据」模板：只有失败态与未配置实例需要它。
const HEALTHY_BALANCE: Record<string, MockRecord["balance"]> = {
  "open-design": {
    currency: "USD",
    included: null,
    purchased: null,
    windows: [
      windowOf("plan:5h", "5 小时", 0.73, 2 * HOUR, { kind: "session", duration: 18000 }),
      windowOf("plan:weekly", "每周", 0.61, 5 * DAY, { kind: "weekly", duration: 604800 }),
    ],
  },
  "deepseek::work": { currency: "CNY", included: null, purchased: 8.6, windows: [] },
};

export function healthyBalanceFor(id: string): MockRecord["balance"] | null {
  return HEALTHY_BALANCE[id] ?? null;
}
