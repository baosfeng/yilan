/// 设置命令边界（契约 §7）。页面只调这一层：DEV 浏览器走 mock，Tauri 里走 invoke，命令未就绪时回落 mock 不崩。
/// 字段一律按 core `SettingsV2` 的 camelCase 传；命令层如回 snake_case 只在这里做一次映射。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import { coreSectionOf } from "./defaults";
import type {
  AboutInfo,
  ClipStorage,
  DeepPartial,
  PermissionState,
  ProviderRow,
  SectionId,
  Settings,
  SoundEntry,
  TokenSettingsOverview,
} from "./types";

let fallbackNoticeShown = false;

async function mock() {
  return (await import("./mock")).mockSettings;
}

async function withMock<T>(call: () => Promise<T>, fallback: () => Promise<T>): Promise<T> {
  if (isMockMode) return fallback();
  try {
    return await call();
  } catch (error) {
    if (!fallbackNoticeShown) {
      fallbackNoticeShown = true;
      console.warn("[settings] 命令不可用，回落 mock：", error);
    }
    return fallback();
  }
}

export function settingsGet(): Promise<Settings> {
  return withMock(() => invoke<Settings>("settings_get"), async () => (await mock()).get());
}

export function settingsPatch(patch: DeepPartial<Settings>): Promise<Settings> {
  return withMock(
    () => invoke<Settings>("settings_patch", { patch }),
    async () => (await mock()).patch(patch),
  );
}

export function settingsResetSection(section: SectionId): Promise<Settings> {
  return withMock(
    () => invoke<Settings>("settings_reset_section", { section: coreSectionOf(section) }),
    async () => (await mock()).resetSection(section),
  );
}

export function settingsMigrationStatus(): Promise<{ version: number; report: unknown; error?: string | null }> {
  return withMock(
    () => invoke("settings_migration_status"),
    async () => (await mock()).migrationStatus(),
  );
}

export function settingsRestoreBackup(): Promise<Settings> {
  return withMock(() => invoke<Settings>("settings_restore_backup"), async () => (await mock()).restoreBackup());
}

export function autostartGet(): Promise<{ enabled: boolean; reason?: string | null }> {
  return withMock(() => invoke("autostart_get"), async () => (await mock()).autostart());
}

export function autostartSet(enabled: boolean): Promise<{ enabled: boolean; reason?: string | null }> {
  return withMock(
    () => invoke("autostart_set", { enabled }),
    async () => (await mock()).setAutostart(enabled),
  );
}

export function systemPermissionStatus(): Promise<PermissionState[]> {
  return withMock(
    async () => {
      const rows = await invoke<Record<string, unknown>[]>("system_permission_status");
      return rows.map((row) => ({
        kind: String(row.kind) as PermissionState["kind"],
        state: String(row.state) as PermissionState["state"],
        actionable: Boolean(row.actionable),
        deepLink: (row.deepLink ?? row.deep_link ?? null) as string | null,
      }));
    },
    async () => (await mock()).permissions(),
  );
}

export function systemPermissionOpen(kind: string): Promise<boolean> {
  return withMock(
    () => invoke<boolean>("system_permission_open", { kind }),
    async () => (await mock()).previewSound(kind),
  );
}

/// M14.1 权限页：五类快照（屏幕录制 / 辅助功能 / 通知 / 剪贴板 / 开机自启）。
export function permissionsSnapshot(): Promise<PermissionState[]> {
  return withMock(
    async () => {
      const rows = await invoke<Record<string, unknown>[]>("permissions_snapshot");
      return rows.map((row) => ({
        kind: String(row.kind) as PermissionState["kind"],
        state: String(row.state) as PermissionState["state"],
        actionable: Boolean(row.actionable),
        deepLink: (row.deepLink ?? row.deep_link ?? null) as string | null,
        detail: (row.detail ?? null) as string | null,
      }));
    },
    async () => (await mock()).permissions(),
  );
}

export function permissionsOpenSettings(kind: string): Promise<boolean> {
  return withMock(
    () => invoke<boolean>("permissions_open_settings", { kind }),
    async () => (await mock()).permissionOpenSettings(kind),
  );
}

/// Token 设置页：真实会话目录 / 索引状态 / 解压探针。
export function tokenSettingsOverview(): Promise<TokenSettingsOverview> {
  return withMock(
    () => invoke<TokenSettingsOverview>("token_settings_overview"),
    async () => (await mock()).tokenOverview(),
  );
}

/// 重建索引：复用现有 `token_rebuild` 命令（清空索引后重扫，不动原始会话文件）。
export function tokenRebuildIndex(): Promise<void> {
  return withMock(
    async () => {
      await invoke("token_rebuild");
    },
    async () => {
      (await mock()).rebuildToken();
    },
  );
}

export function aboutInfo(): Promise<AboutInfo> {
  return withMock(() => invoke<AboutInfo>("about_info"), async () => (await mock()).about());
}

/// 实例的运行态（凭据是否配置、刷新节奏）来自额度命令；启用开关在 settings.billing.enabled。
export function providerRows(): Promise<ProviderRow[]> {
  return withMock(
    async () => {
      const snapshot = await invoke<Record<string, unknown>>("billing_snapshot");
      const rows = (snapshot.instances ?? snapshot.billing_instances ?? []) as Record<string, unknown>[];
      return rows.map((row) => ({
        id: String(row.id),
        provider: String(row.provider ?? row.kind ?? ""),
        title: String(row.title ?? row.provider ?? row.kind ?? ""),
        configured: Boolean(row.configured ?? row.hasCredential ?? row.has_credential),
        intervalSec: Number(row.intervalSec ?? row.interval_sec ?? 120),
        lastRefreshAt: (row.lastRefreshAt ?? row.last_refresh_at ?? null) as number | null,
      }));
    },
    async () => (await mock()).providers(),
  );
}

export function billingSetEnabled(instanceId: string, enabled: boolean): Promise<ProviderRow[]> {
  return withMock(
    async () => {
      await invoke("billing_set_enabled", { instanceId, enabled });
      return providerRows();
    },
    async () => (await mock()).billingSetEnabled(instanceId, enabled),
  );
}

export function billingSaveCredential(instanceId: string, credential: string): Promise<ProviderRow[]> {
  return withMock(
    async () => {
      await invoke("billing_save_credential", { instanceId, credential });
      return providerRows();
    },
    async () => (await mock()).billingSaveCredential(instanceId, credential),
  );
}

export function billingClearCredential(instanceId: string): Promise<ProviderRow[]> {
  return withMock(
    async () => {
      await invoke("billing_clear_credential", { instanceId });
      return providerRows();
    },
    async () => (await mock()).billingClearCredential(instanceId),
  );
}

export function clipboardStorage(): Promise<ClipStorage> {
  return withMock(
    async () => {
      const status = await invoke<Record<string, unknown>>("clipboard_status");
      return {
        itemCount: Number(status.item_count ?? status.itemCount ?? 0),
        capacityBytes: Number(status.capacity_bytes ?? status.capacityBytes ?? 0),
        usedBytes: Number(status.used_bytes ?? status.usedBytes ?? 0),
        imageDirBytes: Number(status.image_dir_bytes ?? status.imageDirBytes ?? 0),
        clipboardAccess: String(status.clipboard_access ?? status.clipboardAccess ?? "unknown") as ClipStorage["clipboardAccess"],
        accessibility: Boolean(status.accessibility),
      };
    },
    async () => (await mock()).clipStorage(),
  );
}

export function clipboardClear(): Promise<boolean> {
  return withMock(() => invoke<boolean>("clipboard_clear"), async () => (await mock()).clearClipboard());
}

/// 退出应用：桌面端走 app_quit；浏览器预览没有进程可退，关掉设置窗口即可。
export async function quitApp(): Promise<void> {
  if (isMockMode) return;
  try {
    await invoke("app_quit");
  } catch {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().close();
  }
}

export function notifyPreview(event: string): Promise<boolean> {
  return withMock(
    () => invoke<boolean>("notify_preview", { event }),
    async () => (await mock()).previewEvent(event),
  );
}

export function notifySoundList(): Promise<SoundEntry[]> {
  return withMock(
    async () => invoke<SoundEntry[]>("notify_sound_list"),
    async () => (await mock()).sounds(),
  );
}

/// 自定义音效上传：真实实现由桌面端读文件后登记，UI 只传文件名（签名待命令层落地时对齐）。
export function notifySoundUpload(name: string): Promise<SoundEntry[]> {
  return withMock(
    async () => invoke<SoundEntry[]>("notify_sound_upload", { name }),
    async () => (await mock()).addSound(name),
  );
}

export function notifySoundDelete(id: string): Promise<SoundEntry[]> {
  return withMock(
    async () => invoke<SoundEntry[]>("notify_sound_delete", { id }),
    async () => (await mock()).deleteSound(id),
  );
}

/// 目录选择：Tauri 侧等 M8 落对话框命令；浏览器里回 mock 目录，保证按钮有反馈。
export function pickDirectory(): Promise<string | null> {
  return withMock(
    () => invoke<string | null>("settings_pick_directory", { kind: "directory" }),
    async () => (await mock()).pickDirectory(),
  );
}
