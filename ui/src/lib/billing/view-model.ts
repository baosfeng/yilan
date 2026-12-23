/// 额度域视图解析 / 空态文案 / 凭据校验（纯函数，无 Svelte 与 DOM 依赖，node 单测可直接加载）。
/// 路由契约见 docs/46 §2：detail 缺省即主屏；兼容既有 screen/expand/cred 查询参数。
import type { BillingSnapshot, InstanceView } from "./types";

export type ProviderVariant = "quota" | "balance" | "key" | "error";

export interface ProviderDetailRef {
  kind: string;
  variant: ProviderVariant;
  /// 原型视图 id（billing--detail-*）；通用 provider 为 quota-<kind> 等。
  viewId: string;
  /// 原型 data-od-id 前缀（claude=cl / codex=cx / cursor=cu / deepseek=ds / moonshot=ms / openrouter=or / open-design=eo）。
  anchorPrefix: string | null;
}

export type BillingView =
  | { kind: "main" }
  | { kind: "empty" }
  | { kind: "instances" }
  | { kind: "ollama" }
  | { kind: "merged"; provider: string }
  | { kind: "usage" }
  | { kind: "credential"; instanceId: string | null; provider: string | null; from: string }
  | { kind: "provider"; detail: ProviderDetailRef; instanceId: string | null };

/// kind → 原型详情路由；未单独画原型的 provider 用通用配额详情（同样可点进）。
const DETAIL_FOR_KIND: Record<string, string> = {
  claude: "quota-claude",
  codex: "quota-codex",
  cursor: "quota-cursor",
  deepseek: "balance-deepseek",
  moonshot: "balance-moonshot",
  openrouter: "key-openrouter",
  "open-design": "error-open-design",
  ollama: "ollama",
};

const ANCHOR_PREFIX: Record<string, string> = {
  claude: "cl",
  codex: "cx",
  cursor: "cu",
  deepseek: "ds",
  moonshot: "ms",
  openrouter: "or",
  "open-design": "eo",
};

const DETAIL_ID = /^(quota|balance|key|error)-([a-z0-9][a-z0-9-]*)$/;

export function detailForKind(kind: string): string {
  return DETAIL_FOR_KIND[kind] ?? `quota-${kind}`;
}

/// 解析 detail=<variant>-<kind>；ollama 走独立详情视图，不在此解析。
export function parseProviderDetail(detail: string): ProviderDetailRef | null {
  const matched = DETAIL_ID.exec(detail);
  if (!matched) return null;
  const variant = matched[1] as ProviderVariant;
  const kind = matched[2];
  if (kind === "ollama") return null;
  return { kind, variant, viewId: detail, anchorPrefix: ANCHOR_PREFIX[kind] ?? null };
}

/// 原型文件名/旧 hash 的 from 值 → 生产 detail id。
export function normalizeFrom(from: string | null | undefined): string {
  if (!from) return "instances";
  const aliases: Record<string, string> = {
    "panel--billing": "main",
    "panel--billing-expanded": "ollama",
    "panel--billing-merged": "merged",
    "billing--instances": "instances",
    "billing--usage-chart": "usage-chart",
    "billing--detail-quota-claude": "quota-claude",
    "billing--detail-quota-codex": "quota-codex",
    "billing--detail-quota-cursor": "quota-cursor",
    "billing--detail-balance-deepseek": "balance-deepseek",
    "billing--detail-balance-moonshot": "balance-moonshot",
    "billing--detail-key-openrouter": "key-openrouter",
    "billing--detail-error-open-design": "error-open-design",
    main: "main",
  };
  return aliases[from] ?? from;
}

function credentialView(params: Record<string, string | undefined>): BillingView {
  const instanceId = params.instance ?? params.cred ?? null;
  return {
    kind: "credential",
    instanceId,
    provider: params.provider ?? null,
    from: normalizeFrom(params.from),
  };
}

export function resolveView(detail: string | null | undefined, params: Record<string, string | undefined>): BillingView {
  if (!detail) {
    if (params.screen === "instances") return { kind: "instances" };
    if (params.cred) return credentialView(params);
    if (params.expand) {
      const expand = params.expand;
      if (expand === "ollama") return { kind: "ollama" };
      const kind = expand.includes("::") ? expand.slice(0, expand.indexOf("::")) : expand;
      const parsed = parseProviderDetail(detailForKind(kind));
      if (parsed) return { kind: "provider", detail: parsed, instanceId: expand.includes("::") ? expand : null };
    }
    return { kind: "main" };
  }
  if (detail === "instances") return { kind: "instances" };
  if (detail === "ollama") return { kind: "ollama" };
  if (detail === "empty") return { kind: "empty" };
  if (detail === "merged") return { kind: "merged", provider: params.kind ?? params.provider ?? "" };
  if (detail === "usage-chart") return { kind: "usage" };
  if (detail === "credential") return credentialView(params);
  const parsed = parseProviderDetail(detail);
  if (parsed) return { kind: "provider", detail: parsed, instanceId: params.instance ?? null };
  return { kind: "main" };
}

/// 当前视图对应的 detail id（用于凭据弹层的 from 与返回）。
export function detailIdOf(view: BillingView): string {
  switch (view.kind) {
    case "main": return "main";
    case "empty": return "empty";
    case "instances": return "instances";
    case "ollama": return "ollama";
    case "merged": return "merged";
    case "usage": return "usage-chart";
    case "credential": return "credential";
    case "provider": return view.detail.viewId;
  }
}

/// 凭据弹层关闭后回到来源页（Esc / × / 取消 / 遮罩）。
export function credentialReturnDetail(from: string | null | undefined): string | null {
  const normalized = normalizeFrom(from);
  return normalized === "main" || normalized === "credential" ? null : normalized;
}

/// 回到来源页时保留的上下文参数（账号 / provider）。
export function credentialReturnParams(view: Extract<BillingView, { kind: "credential" }>): Record<string, string> {
  const from = normalizeFrom(view.from);
  const params: Record<string, string> = {};
  if (from === "main" || from === "instances" || from === "ollama" || from === "usage-chart") return params;
  if (from === "merged") {
    if (view.provider) params.kind = view.provider;
    return params;
  }
  if (view.instanceId) params.instance = view.instanceId;
  return params;
}

/// 详情页按 kind + 可选 instance 取实例：指定实例 → 可见 → 已配置 → 第一个。
export function pickInstance(instances: InstanceView[], kind: string, instanceId?: string | null): InstanceView | null {
  const ofKind = instances.filter((item) => item.kind === kind);
  if (instanceId) {
    const exact = ofKind.find((item) => item.id === instanceId);
    if (exact) return exact;
  }
  return ofKind.find((item) => item.visible) ?? ofKind.find((item) => item.configured) ?? ofKind[0] ?? null;
}

export interface EmptyCopy {
  band: string;
  title: string;
  hint: string;
  button: string;
}

/// 空态 / 未配置 / 已停用文案（与原型 panel--billing-empty 两态一致）。
export function emptyPresentation(snapshot: BillingSnapshot | null): EmptyCopy {
  const instances = snapshot?.instances ?? [];
  const total = instances.length;
  const configured = instances.filter((item) => item.configured).length;
  const visible = instances.filter((item) => item.visible).length;
  if (configured === 0) {
    return {
      band: `0 个可见实例 · ${total} 个未配置 · 0 窗口 · 暂无数据`,
      title: "还没有配置任何额度来源",
      hint: total > 0
        ? `${total} 个来源等待配置凭据（API Key 或 Cookie），只保存在本机密文存储。`
        : "添加一个 provider 并填入凭据后，这里会显示余额与限额。",
      button: "去管理额度来源",
    };
  }
  return {
    band: `${total} 个实例 · ${configured} 个已配置 · ${visible} 个可见 · 来源已停用`,
    title: "没有可显示的额度来源",
    hint: "已配置的来源都被停用了，去「额度来源」里启用。",
    button: "去启用来源",
  };
}

/// 凭据表单校验（空 → 失焦提示；其余为格式错误）。
export function credentialIssue(kind: string, value: string): string {
  if (!value) return "请粘贴凭据后再保存";
  if (kind === "open-design" && /^bearer\s/i.test(value)) {
    return "Open Design 只认 Cookie：请粘贴 session_token 的值，不要带 Bearer 前缀";
  }
  if (/\s/.test(value)) return "凭据格式不正确：不能包含空格或换行";
  if (value.length < 12) return "凭据过短，看起来不完整（至少 12 位）";
  return "";
}

/// 凭据保存后的恢复标记（与原型 sessionStorage bt-cred-saved 同口径，仅存标记不存凭据）。
export function recoveryKey(instanceId: string): string {
  return `yilan-billing-cred-saved:${instanceId}`;
}
