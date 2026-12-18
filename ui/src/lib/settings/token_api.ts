/**
 * Token 设置页的 invoke 包装与纯设置读取（不经过 api.ts 的 withMock 静默回落）。
 * - 真实 Tauri：`settings_get` / `settings_patch` / `token_settings_overview` / `token_rebuild`，失败原样抛出；
 * - DEV 浏览器（isMockMode）：显式走 `mockSettings`，方便离屏预览。
 */
import type { DeepPartial, Settings, TokenSettingsOverview } from "./types";
import type { TokenPricingStatus } from "../token/types";

export const TOKEN_SOURCE_IDS = [
  "dsh",
  "claude-code",
  "codex",
  "opencode",
  "gemini",
  "copilot",
  "openclaw",
] as const;
export const TOKEN_INTERVAL_MIN_MS = 60_000;
export const TOKEN_INTERVAL_MAX_MS = 3_600_000;
export const TOKEN_INTERVAL_DEFAULT_MS = 60_000;

/// 每来源启用默认值（core `TokenSettings::default()` 同口径）：七类均开；缺失条目按 true（取既有行为）。
export function tokenSourceEnabled(settings: Settings, id: string): boolean {
  const entry = settings.token.source[id];
  return entry ? entry.enabled : true;
}

/// `token.source.<id>.rootPath`（空字符串 = 用默认根）。
export function tokenSourceRootPath(settings: Settings, id: string): string {
  return settings.token.source[id]?.rootPath ?? "";
}

/// 顶层 `harness.sessionsRootPath`；兼容 DEV mock 旧形状（嵌在 token.harness 里）。
export function harnessRootPath(settings: Settings): string {
  return settings.harness?.sessionsRootPath ?? settings.token.harness?.sessionsRootPath ?? "";
}

/// 设置存毫秒；UI 以秒展示（四舍五入，秒级控件）。
export function tokenIntervalSeconds(intervalMs: number): number {
  return Math.round(intervalMs / 1000);
}

/// 秒 → 毫秒并按 core 夹紧范围归一（60s–3600s），避免控件写入越界值。
export function tokenIntervalMs(seconds: number): number {
  const ms = Number.isFinite(seconds) ? Math.round(seconds * 1000) : TOKEN_INTERVAL_DEFAULT_MS;
  return Math.min(TOKEN_INTERVAL_MAX_MS, Math.max(TOKEN_INTERVAL_MIN_MS, ms));
}

async function mockSettings() {
  return (await import("./mock")).mockSettings;
}

async function mockMode(): Promise<boolean> {
  const { isMockMode } = await import("../mock");
  return isMockMode;
}

export async function tokenSettingsGet(): Promise<Settings> {
  if (await mockMode()) return (await mockSettings()).get();
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<Settings>("settings_get");
}

export async function tokenSettingsPatch(patch: DeepPartial<Settings>): Promise<Settings> {
  if (await mockMode()) return (await mockSettings()).patch(patch);
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<Settings>("settings_patch", { patch });
}

export async function tokenSettingsOverview(): Promise<TokenSettingsOverview> {
  if (await mockMode()) return (await mockSettings()).tokenOverview();
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<TokenSettingsOverview>("token_settings_overview");
}

export async function tokenRebuildIndex(): Promise<void> {
  if (await mockMode()) {
    (await mockSettings()).rebuildToken();
    return;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("token_rebuild");
}

/// 定价快照状态 / 立即刷新：与 Token 面板共用 `token/api.ts` 的命令封装与 mock。
export async function tokenPricingStatus(): Promise<TokenPricingStatus> {
  return (await import("../token/api")).tokenPricingStatus();
}

export async function tokenPricingRefresh(): Promise<TokenPricingStatus> {
  return (await import("../token/api")).tokenPricingRefresh();
}
