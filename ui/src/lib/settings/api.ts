/// 设置命令边界（契约 §7）。页面只调这一层：DEV 浏览器走 mock，Tauri 里走 invoke；
/// 非 mock 模式 invoke 失败一律抛出（只记一次日志），由界面显式报错，不拿 mock 数据冒充真实结果。
/// 字段一律按 core `SettingsV2` 的 camelCase 传；命令层如回 snake_case 只在这里做一次映射。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import { setNumberUnitStyle } from "../format";
import { coreSectionOf } from "./defaults";
import type {
  AboutInfo,
  ClipStorage,
  DeepPartial,
  PermissionRequestResult,
  PermissionState,
  ProviderRow,
  SectionId,
  Settings,
  SnipHotkeyStatus,
  SoundCatalog,
  SoundEntry,
  TokenSettingsOverview,
  UpdateCheckResult,
} from "./types";

let failureLogged = false;

async function mock() {
  return (await import("./mock")).mockSettings;
}

async function withMock<T>(call: () => Promise<T>, fallback: () => Promise<T>): Promise<T> {
  if (isMockMode) return fallback();
  try {
    return await call();
  } catch (error) {
    if (!failureLogged) {
      failureLogged = true;
      console.error("[settings] 命令失败：", error);
    }
    throw error;
  }
}

/// 每次读到设置都同步数值单位档给 format.ts 的全局格式化入口；
/// 面板与设置窗口各自是独立 JS 上下文，放两者共同经过的 API 层。
function applyNumberUnitStyle(settings: Settings): Settings {
  setNumberUnitStyle(settings.display?.numberUnitStyle);
  return settings;
}

export function settingsGet(): Promise<Settings> {
  return withMock(() => invoke<Settings>("settings_get"), async () => (await mock()).get()).then(applyNumberUnitStyle);
}

export function settingsPatch(patch: DeepPartial<Settings>): Promise<Settings> {
  return withMock(
    () => invoke<Settings>("settings_patch", { patch }),
    async () => (await mock()).patch(patch),
  ).then(applyNumberUnitStyle);
}

export function settingsResetSection(section: SectionId): Promise<Settings> {
  return withMock(
    () => invoke<Settings>("settings_reset_section", { section: coreSectionOf(section) }),
    async () => (await mock()).resetSection(section),
  ).then(applyNumberUnitStyle);
}

export function settingsMigrationStatus(): Promise<{ version: number; report: unknown; error?: string | null }> {
  return withMock(
    () => invoke("settings_migration_status"),
    async () => (await mock()).migrationStatus(),
  );
}

export function settingsRestoreBackup(): Promise<Settings> {
  return withMock(() => invoke<Settings>("settings_restore_backup"), async () => (await mock()).restoreBackup()).then(
    applyNumberUnitStyle,
  );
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

/// 显式申请权限（用户点击「授权」）：屏幕录制 / 辅助功能 / 通知触发原生申请，其余只回读状态。
export function systemPermissionRequest(kind: string): Promise<PermissionRequestResult> {
  return withMock(
    () => invoke<PermissionRequestResult>("system_permission_request", { kind }),
    async () => (await mock()).permissionRequest(kind),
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

/// 检查更新：查询 GitHub Releases 最新正式版并与当前版本比较；只检查，不下载 / 安装。
export function checkUpdate(): Promise<UpdateCheckResult> {
  return withMock(
    () => invoke<UpdateCheckResult>("update_check"),
    async () => (await mock()).updateCheck(),
  );
}

/// 实例的运行态（启用位、凭据是否配置、刷新节奏）全部来自 billing_snapshot 的 InstanceView。
/// 启用位唯一真源是 SQLite billing_instance，不再读写 settings.billing.enabled（M15 对齐）。
export interface ProviderRowState extends ProviderRow {
  enabled: boolean;
}

/// DEV 浏览器 mock 没有 SQLite 运行态，也不再把 settings.billing.enabled 当启用位假真源（mock.ts 不在本轮
/// write scope）：启用位只在 API 层的 mock 内存里维护。真实 Tauri 路径唯一真源仍是 billing_snapshot。
const mockProviderEnabled = new Map<string, boolean>();

async function mockProviderRows(): Promise<ProviderRowState[]> {
  const m = await mock();
  return m.providers().map((row) => ({ ...row, enabled: mockProviderEnabled.get(row.id) ?? true }));
}

export function providerRows(): Promise<ProviderRowState[]> {
  return withMock(
    async () => {
      const snapshot = await invoke<Record<string, unknown>>("billing_snapshot");
      const rows = (snapshot.instances ?? snapshot.billing_instances ?? []) as Record<string, unknown>[];
      return rows.map((row): ProviderRowState => ({
        id: String(row.id),
        provider: String(row.provider ?? row.kind ?? ""),
        title: String(row.title ?? row.provider ?? row.kind ?? ""),
        enabled: Boolean(row.enabled ?? true),
        configured: Boolean(row.configured ?? row.hasCredential ?? row.has_credential),
        intervalSec: Number(row.intervalSec ?? row.interval_sec ?? 120),
        lastRefreshAt: (row.lastRefreshAt ?? row.last_refresh_at ?? null) as number | null,
      }));
    },
    mockProviderRows,
  );
}

export function billingSetEnabled(instanceId: string, enabled: boolean): Promise<ProviderRowState[]> {
  return withMock(
    async () => {
      await invoke("billing_set_enabled", { instanceId, enabled });
      return providerRows();
    },
    async () => {
      mockProviderEnabled.set(instanceId, enabled);
      return mockProviderRows();
    },
  );
}

export function billingSaveCredential(instanceId: string, credential: string): Promise<ProviderRowState[]> {
  return withMock(
    async () => {
      await invoke("billing_save_credential", { instanceId, credential });
      return providerRows();
    },
    async () => {
      (await mock()).billingSaveCredential(instanceId, credential);
      return mockProviderRows();
    },
  );
}

export function billingClearCredential(instanceId: string): Promise<ProviderRowState[]> {
  return withMock(
    async () => {
      await invoke("billing_clear_credential", { instanceId });
      return providerRows();
    },
    async () => {
      (await mock()).billingClearCredential(instanceId);
      return mockProviderRows();
    },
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
        hotkeyAvailable: Boolean(status.hotkey_available ?? status.hotkeyAvailable ?? false),
        hotkeyState: String(status.hotkey_state ?? status.hotkeyState ?? ""),
        hotkeyReason: (status.hotkey_reason ?? status.hotkeyReason ?? null) as string | null,
      };
    },
    async () => (await mock()).clipStorage(),
  );
}

/// 截图热键注册状态：真实后端读运行态；mock 走 mock.ts 的可控延迟 / 失败态。
export function snipHotkeysStatus(): Promise<SnipHotkeyStatus[]> {
  return withMock(
    () => invoke<SnipHotkeyStatus[]>("snip_hotkeys_status"),
    async () => (await mock()).snipHotkeysStatus(),
  );
}

/// 保存后按当前配置立即重注册并返回最新状态（幂等；取代定时器猜测）。
export function snipHotkeysSync(): Promise<SnipHotkeyStatus[]> {
  return withMock(
    () => invoke<SnipHotkeyStatus[]>("snip_hotkeys_sync"),
    async () => (await mock()).snipHotkeysSync(),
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

/// 音效库：与普通命令同一语义（mock 走 mock，Tauri 失败抛出），由界面显式报错。
export function notifySoundList(): Promise<SoundEntry[]> {
  return withMock(
    () => invoke<SoundEntry[]>("notify_sound_list"),
    async () => (await mock()).sounds(),
  );
}

/// 音效目录：当前音色设置 + 14 条系统音 + 自定义文件（契约 §1.3）。
export function notifySoundCatalog(): Promise<SoundCatalog> {
  return withMock(
    () => invoke<SoundCatalog>("notify_sound_catalog"),
    async () => (await mock()).soundCatalog(),
  );
}

function fileNameOf(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/// 自定义音效上传：`path` 来自系统文件选择器（`pickFile()`），后端校验并复制进 `…/yilan/sounds`。
export function notifySoundUpload(path: string): Promise<SoundEntry[]> {
  return withMock(
    () => invoke<SoundEntry[]>("notify_sound_upload", { path }),
    async () => (await mock()).addSound(fileNameOf(path)),
  );
}

export function notifySoundDelete(id: string): Promise<SoundEntry[]> {
  return withMock(
    () => invoke<SoundEntry[]>("notify_sound_delete", { id }),
    async () => (await mock()).deleteSound(id),
  );
}

/// 试听自定义音效：后端按 `notify.inAppVolume` 播放库内文件。
export function notifySoundPreview(id: string): Promise<void> {
  return withMock(
    () => invoke<void>("notify_sound_preview", { id }),
    async () => {
      const m = await mock();
      m.previewSound(id);
    },
  );
}

/// 目录选择：系统原生对话框；取消返回 null。非 mock 模式失败抛出。
export function pickDirectory(): Promise<string | null> {
  return withMock(
    () => invoke<string | null>("settings_pick_directory", { kind: "directory" }),
    async () => (await mock()).pickDirectory(),
  );
}

/// 文件选择（音效上传用）：返回所选文件路径，取消返回 null。
export function pickFile(): Promise<string | null> {
  return withMock(
    () => invoke<string | null>("settings_pick_directory", { kind: "file" }),
    async () => "~/Downloads/mock-ding.wav",
  );
}
