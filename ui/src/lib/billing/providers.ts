/// 16 家 provider 的展示元数据（M5 9 家 + M13.10 追加 4 家 + M16.4 追加 Amp / Devin / Muse Code）。
/// 只放 UI 需要的：展示名、symbol、凭据提示。端点 / 认证 / 解析全部在后端。
import type { BillingRange } from "./types";

export interface ProviderMeta {
  kind: string;
  name: string;
  symbol: string;
  /// 凭据输入框占位：用户到底该粘什么（契约「用户填的是什么」列）。
  credentialHint: string;
  /// 凭据来自哪里的一句话说明。
  credentialNote: string;
  supportsUsage: boolean;
}

export const PROVIDERS: ProviderMeta[] = [
  {
    kind: "claude",
    name: "Claude",
    symbol: "sparkles",
    credentialHint: "OAuth access token",
    credentialNote: "claude /login 后拿到的 access token",
    supportsUsage: false,
  },
  {
    kind: "codex",
    name: "Codex",
    symbol: "terminal.fill",
    credentialHint: "OAuth access token",
    credentialNote: "~/.codex/auth.json 里的 access_token（程序不自动读取该文件）",
    supportsUsage: false,
  },
  {
    kind: "cursor",
    name: "Cursor",
    symbol: "cursorarrow.rays",
    credentialHint: "WorkosCursorSessionToken Cookie",
    credentialNote: "浏览器 Cookie 里 WorkosCursorSessionToken 的值，也接受整条 Cookie",
    supportsUsage: false,
  },
  {
    kind: "deepseek",
    name: "DeepSeek",
    symbol: "brain.head.profile",
    credentialHint: "DeepSeek API Key",
    credentialNote: "platform.deepseek.com 的 API Key",
    supportsUsage: false,
  },
  {
    kind: "moonshot",
    name: "Moonshot / Kimi",
    symbol: "moon.stars",
    credentialHint: "Moonshot API Key",
    credentialNote: "国内站与 api.moonshot.ai 国际站是同一 kind 的两个实例",
    supportsUsage: false,
  },
  {
    kind: "openrouter",
    name: "OpenRouter",
    symbol: "arrow.triangle.branch",
    credentialHint: "OpenRouter API Key",
    credentialNote: "openrouter.ai/keys 生成的 Key",
    supportsUsage: false,
  },
  {
    kind: "ollama",
    name: "Ollama",
    symbol: "cloud",
    credentialHint: "Ollama API Key",
    credentialNote: "ollama.com 账号设置里的 API Key（唯一提供用量明细的一家）",
    supportsUsage: true,
  },
  {
    kind: "open-design",
    name: "Open Design",
    symbol: "paintpalette",
    credentialHint: "__Secure-better-auth.session_token Cookie",
    credentialNote: "浏览器 Cookie __Secure-better-auth.session_token 的值（只认 Cookie，Bearer 一律 401）",
    supportsUsage: false,
  },
  {
    kind: "opencode-go",
    name: "OpenCode Go",
    symbol: "terminal",
    credentialHint: "OpenCode Go API Key（sk-…）",
    credentialNote: "与推理同一把 Go API Key",
    supportsUsage: false,
  },
  {
    kind: "copilot",
    name: "GitHub Copilot",
    symbol: "copilot",
    credentialHint: "GitHub OAuth / PAT（gho_… 或 ghp_…）",
    credentialNote: "GitHub Copilot 会话令牌 / 个人访问令牌；请求用 Authorization: token（非公开接口，需真实凭据验证）",
    supportsUsage: false,
  },
  {
    kind: "gemini",
    name: "Gemini (Antigravity)",
    symbol: "gemini",
    credentialHint: "本地 Antigravity CLI（agy usage --json）",
    credentialNote: "需安装 agy 1.5.22+ 并登录；刷新时在本机执行 agy usage --json（30s 超时）；凭据栏保存任意占位文本即可启用实例，它不会被发送",
    supportsUsage: false,
  },
  {
    kind: "zai",
    name: "Z.ai",
    symbol: "zai",
    credentialHint: "Z.ai API Key",
    credentialNote: "z.ai 的 GLM Coding Plan API Key（Authorization: Bearer；非公开接口，需真实凭据验证）",
    supportsUsage: false,
  },
  {
    kind: "grok",
    name: "Grok",
    symbol: "grok",
    credentialHint: "Grok CLI 的 OAuth access token",
    credentialNote: "Grok CLI 登录后的 access token（Bearer + X-XAI-Token-Auth: xai-grok-cli；非公开接口，需真实凭据验证）",
    supportsUsage: false,
  },
  {
    kind: "amp",
    name: "Amp",
    symbol: "amp",
    credentialHint: "Amp access token",
    credentialNote: "Amp CLI 登录后的 access token（约 5 分钟有效，本版本不做自动续期）；请求走 ampcode.com 内部 RPC（非公开接口）",
    supportsUsage: false,
  },
  {
    kind: "devin",
    name: "Devin",
    symbol: "devin",
    credentialHint: "Devin CLI 会话 token",
    credentialNote: "Devin 登录后的 session token（裸 token 会自动补 devin-session-token$ 前缀；请求 metadata 在 body 里，非公开接口）",
    supportsUsage: false,
  },
  {
    kind: "muse",
    name: "Muse Code",
    symbol: "muse",
    credentialHint: "Muse Code 登录 token（dca:…）",
    credentialNote: "Meta 设备码登录后的 token（Bearer + x-api-version: 1.0.0）；响应里的推理 api_key 不读取、不落盘",
    supportsUsage: false,
  },
];

export const PROVIDER_MAP: Record<string, ProviderMeta> = Object.fromEntries(
  PROVIDERS.map((p) => [p.kind, p]),
);

export function providerMeta(kind: string): ProviderMeta {
  return (
    PROVIDER_MAP[kind] ?? {
      kind,
      name: kind,
      symbol: "dot",
      credentialHint: "API Key 或 Cookie",
      credentialNote: "粘贴该服务商控制台里的凭据",
      supportsUsage: false,
    }
  );
}

/// 主屏 / 详情页的字母徽记（与原型 ph-b-sym / bt-psym 一致）；未知 provider 回退名称首字母。
export function providerLetter(kind: string): string {
  const letters: Record<string, string> = {
    claude: "C",
    codex: "X",
    cursor: "C",
    deepseek: "D",
    moonshot: "M",
    openrouter: "R",
    ollama: "O",
    "open-design": "D",
  };
  return letters[kind] ?? (PROVIDER_MAP[kind]?.name ?? kind).charAt(0).toUpperCase();
}

/// slug 规则与契约一致：^[a-z0-9][a-z0-9-]{0,23}$（实例 id = kind::slug）。
export function isValidSlug(slug: string): boolean {
  return /^[a-z0-9][a-z0-9-]{0,23}$/.test(slug);
}

export const RANGE_OPTIONS: { id: BillingRange; label: string }[] = [
  { id: "24h", label: "24 小时" },
  { id: "7d", label: "7 天" },
  { id: "30d", label: "30 天" },
];
