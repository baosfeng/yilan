/// DEV 内存 mock：`?window=settings` 在纯浏览器里要能跑完整交互。
/// 设置落 localStorage（camelCase，与 core SettingsV2 同形）；额度实例与凭据状态是运行态，只活在内存。
import { BILLING_KINDS, cloneSettings, defaultSettings, resetSection } from "./defaults";
import { mergeInto } from "./patch";
import { APP_VERSION } from "../version";
import { formatHotkey, validateHotkey } from "./hotkey";
import type {
  AboutInfo,
  ClipStorage,
  DeepPartial,
  PermissionKind,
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

export { mergeInto };

const STORAGE_KEY = "yilan.settings.mock";

function load(): Settings {
  const base = defaultSettings();
  /// 原型 parity / 日常 dev：已读过的用户不自动弹首启引导；`?onboarding=1` 直达向导态。
  if (mockParam("onboarding") !== "1") base.general.onboardingCompleted = true;
  /// mock 里预置 M5 已登记的 9 家实例（真实环境由额度页/迁移写入）。
  base.billing.instances = BILLING_KINDS.map((kind) => ({ id: `${kind.id}-default`, provider: kind.id }));
  for (const [index, kind] of BILLING_KINDS.entries()) base.billing.enabled[`${kind.id}-default`] = index < 3;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) return mergeInto(base, JSON.parse(raw));
  } catch {
    /// 隐私模式 / 坏 JSON：回默认值，不阻断窗口渲染。
  }
  return base;
}

let state: Settings = load();

function mockParam(name: string): string | null {
  return typeof location !== "undefined" ? new URLSearchParams(location.search).get(name) : null;
}

const SNIP_HOTKEY_ROWS: { action: string; label: string; chord: string; display: string }[] = [
  { action: "region", label: "区域截图", chord: "ctrl+shift+s", display: "⌃⇧S" },
  { action: "window", label: "窗口截图", chord: "ctrl+shift+w", display: "⌃⇧W" },
  { action: "fullScreen", label: "全屏截图", chord: "ctrl+shift+f", display: "⌃⇧F" },
  { action: "scroll", label: "滚动截图", chord: "ctrl+shift+l", display: "⌃⇧L" },
  { action: "ocr", label: "识别文字", chord: "ctrl+shift+o", display: "⌃⇧O" },
  { action: "pin", label: "截图并贴图", chord: "ctrl+shift+p", display: "⌃⇧P" },
];

function snipHotkeyStatuses(): SnipHotkeyStatus[] {
  return SNIP_HOTKEY_ROWS.map((row) => ({ ...row, state: "ok", detail: null, implemented: true, note: null }));
}

let snipStatusFailuresLeft: number | null = null;

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/// `?mockSnipHotkeys=error`：首次读取失败（显示「— · 状态未知」+ 重试），重试走 sync 成功。
async function mockSnipHotkeysStatus(): Promise<SnipHotkeyStatus[]> {
  await delay(450);
  if (mockParam("mockSnipHotkeys") === "error") {
    if (snipStatusFailuresLeft === null) snipStatusFailuresLeft = 1;
    if (snipStatusFailuresLeft > 0) {
      snipStatusFailuresLeft -= 1;
      throw new Error("mock：读取截图热键状态失败");
    }
  }
  return snipHotkeyStatuses();
}

/// `?mockClipHotkey=occupied|duplicate|invalid|unsupported|error` 用于造剪贴板热键状态；缺省按当前 mock 热键能力回显。
function mockClipHotkey(): Pick<ClipStorage, "hotkeyAvailable" | "hotkeyState" | "hotkeyReason"> {
  const mode = mockParam("mockClipHotkey");
  const hotkey = state.clipboard.hotkey;
  if (mode === "error") throw new Error("mock：读取剪贴板状态失败");
  if (mode === "occupied" || mode === "duplicate" || mode === "invalid" || mode === "unsupported") {
    const labels: Record<string, string> = { occupied: "可能被其他应用占用", duplicate: "与其它快捷键重复", invalid: "键位无效", unsupported: "该按键不受支持" };
    return { hotkeyAvailable: false, hotkeyState: mode, hotkeyReason: `${formatHotkey(hotkey)} ${labels[mode]}（mock）` };
  }
  const invalid = validateHotkey(hotkey, "clipboard");
  if (invalid) return { hotkeyAvailable: false, hotkeyState: "invalid", hotkeyReason: invalid };
  return { hotkeyAvailable: true, hotkeyState: "ok", hotkeyReason: null };
}

function persist() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    /// 存不下就只保留内存态。
  }
}

/// 凭据状态与刷新节奏不在 settings.json（契约 §2 第 19/21 行），mock 单独存。
interface ProviderRuntime { configured: boolean; intervalSec: number; lastRefreshAt: number | null }
const runtime = new Map<string, ProviderRuntime>(
  BILLING_KINDS.map((kind, index) => [
    `${kind.id}-default`,
    { configured: index < 2, intervalSec: 120, lastRefreshAt: Date.now() - (index + 1) * 47_000 },
  ]),
);

const sounds: SoundEntry[] = [
  { id: "builtin", title: "内建（咔哒）", builtin: true },
  { id: "mock-ding.wav", title: "mock-ding", builtin: false },
  { id: "mock-pop.mp3", title: "mock-pop", builtin: false },
];

/// 与 core `SYSTEM_SOUNDS` 同序的 14 个 macOS 系统音（mock 用）。
const SYSTEM_SOUNDS: SoundEntry[] = [
  ["tink", "Tink"],
  ["pop", "Pop"],
  ["glass", "Glass"],
  ["ping", "Ping"],
  ["morse", "Morse"],
  ["hero", "Hero"],
  ["submarine", "Submarine"],
  ["blow", "Blow"],
  ["bottle", "Bottle"],
  ["frog", "Frog"],
  ["funk", "Funk"],
  ["purr", "Purr"],
  ["basso", "Basso"],
  ["sosumi", "Sosumi"],
].map(([id, title]) => ({ id: `sys:${id}`, title, builtin: true }));

const permissions: PermissionState[] = [
  { kind: "screen_recording", state: "granted", actionable: true, deepLink: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture", detail: null },
  { kind: "accessibility", state: "denied", actionable: true, deepLink: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility", detail: null },
  { kind: "notifications", state: "granted", actionable: true, deepLink: "x-apple.systempreferences:com.apple.Notifications-Settings.extension", detail: null },
  { kind: "clipboard", state: "not_applicable", actionable: false, deepLink: null, detail: null },
  { kind: "autostart", state: "denied", actionable: true, deepLink: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension", detail: null },
];

/// Token 设置页 mock：模拟真实索引线程的状态；rebuild 后短暂 indexing 再回到完成态。
const tokenOverviewState: TokenSettingsOverview = {
  sources: [
    { id: "dsh", label: "DSH", dir: "~/.dsh/sessions", present: true },
    { id: "claude-code", label: "Claude Code", dir: "~/.claude/projects", present: true },
    { id: "codex", label: "Codex", dir: "~/.codex/sessions", present: false },
    { id: "opencode", label: "OpenCode", dir: "~/.local/share/opencode/storage/message", present: false },
    { id: "gemini", label: "Gemini CLI", dir: "~/.gemini/tmp", present: false },
    { id: "copilot", label: "GitHub Copilot CLI", dir: "~/.copilot", present: false },
    { id: "openclaw", label: "OpenClaw", dir: "~/.openclaw", present: false },
  ],
  available: true,
  error: null,
  indexing: false,
  indexedFiles: 128,
  totalFiles: 128,
  eventCount: 48_213,
  lastScanMs: Date.now() - 42_000,
  decompressor: {
    name: "zstd（内嵌 libzstd）",
    available: true,
    detail: "流式解码探针通过；无需外部解压工具",
  },
};

let tokenRebuildTimer: ReturnType<typeof setTimeout> | undefined;

const DIR_POOL = ["~/Pictures/Yilan", "~/Desktop/截图", "~/Downloads/一览接收"];
let dirCursor = 0;

export function resetMockSettings(): Settings {
  localStorage.removeItem(STORAGE_KEY);
  state = load();
  return cloneSettings(state);
}

export const mockSettings = {
  get: (): Settings => cloneSettings(state),
  patch(patch: DeepPartial<Settings>): Settings {
    state = mergeInto(state, patch);
    persist();
    return cloneSettings(state);
  },
  resetSection(section: SectionId): Settings {
    state = resetSection(state, section);
    persist();
    return cloneSettings(state);
  },
  restoreBackup: (): Settings => cloneSettings(state),
  migrationStatus: () => ({ version: state.version, report: null, error: state.migration.lastError }),
  autostart: () => ({ enabled: state.general.launchAtStartup, reason: null as string | null }),
  setAutostart(enabled: boolean) {
    state = mergeInto(state, { general: { launchAtStartup: enabled } });
    persist();
    return { enabled, reason: null as string | null };
  },
  about: (): AboutInfo => ({ version: APP_VERSION, build: "m8-dev", repo: "https://github.com/baosfeng/yilan" }),
  /// 浏览器 mock 不联网：默认返回「暂无已发布版本」；`?mockUpdate=available` 仅用于预览有新版本的样式。
  updateCheck: (): UpdateCheckResult => {
    const demo =
      typeof location !== "undefined" &&
      new URLSearchParams(location.search).get("mockUpdate") === "available";
    if (!demo) return { current: APP_VERSION, latest: null, available: false };
    return {
      current: APP_VERSION,
      latest: {
        version: "99.0.0",
        tag: "v99.0.0",
        url: "https://github.com/baosfeng/yilan/releases",
        publishedAt: new Date().toISOString(),
        notes: "预览：更新说明占位文本。\n- 真实发布说明来自 GitHub Release 的 body。",
      },
      available: true,
    };
  },
  permissions: (): PermissionState[] => permissions.map((item) => ({ ...item })),
  permissionOpenSettings: (_kind: string) => true,
  /// 浏览器 mock 没有系统弹窗：等待 700ms 模拟系统提示，再于 1.2s 后模拟用户点了允许。
  async permissionRequest(kind: string): Promise<PermissionRequestResult> {
    const item = permissions.find((entry) => entry.kind === kind);
    if (!item) return { kind: kind as PermissionKind, requested: false, state: "unknown" };
    if (item.state === "granted" || item.kind === "clipboard" || item.kind === "autostart" || item.kind === "full_disk") {
      return { kind: item.kind, requested: false, state: item.state };
    }
    await new Promise((resolve) => setTimeout(resolve, 700));
    const state = item.state;
    setTimeout(() => {
      item.state = "granted";
    }, 1200);
    return { kind: item.kind, requested: true, state };
  },
  tokenOverview: (): TokenSettingsOverview => ({
    ...tokenOverviewState,
    decompressor: { ...tokenOverviewState.decompressor },
  }),
  rebuildToken() {
    tokenOverviewState.indexing = true;
    clearTimeout(tokenRebuildTimer);
    tokenRebuildTimer = setTimeout(() => {
      tokenOverviewState.indexing = false;
      tokenOverviewState.lastScanMs = Date.now();
      tokenOverviewState.eventCount += 7;
    }, 900);
  },
  clipStorage: (): ClipStorage => ({
    itemCount: 386,
    capacityBytes: 104_857_600,
    usedBytes: 18_734_512,
    imageDirBytes: 12_204_800,
    clipboardAccess: "ok",
    accessibility: true,
    ...mockClipHotkey(),
  }),
  snipHotkeysStatus: mockSnipHotkeysStatus,
  snipHotkeysSync: async (): Promise<SnipHotkeyStatus[]> => {
    await delay(300);
    return snipHotkeyStatuses();
  },
  clearClipboard: () => true,
  providers: (): ProviderRow[] =>
    state.billing.instances.map((instance) => {
      const info = runtime.get(instance.id);
      return {
        id: instance.id,
        provider: instance.provider,
        title: BILLING_KINDS.find((kind) => kind.id === instance.provider)?.title ?? instance.provider,
        configured: info?.configured ?? false,
        intervalSec: info?.intervalSec ?? 120,
        lastRefreshAt: info?.lastRefreshAt ?? null,
      };
    }),
  billingSetEnabled(instanceId: string, enabled: boolean) {
    state = mergeInto(state, { billing: { enabled: { [instanceId]: enabled } } });
    persist();
    return this.providers();
  },
  billingSaveCredential(instanceId: string, _credential: string) {
    const info = runtime.get(instanceId);
    if (info) info.configured = true;
    return this.providers();
  },
  billingClearCredential(instanceId: string) {
    const info = runtime.get(instanceId);
    if (info) info.configured = false;
    return this.providers();
  },
  tokenStatus: () => ({ sources: 1, sessions: 128, lastIndexAt: Date.now() - 600_000 }),
  sounds: (): SoundEntry[] => sounds.map((item) => ({ ...item })),
  soundCatalog: (): SoundCatalog => ({
    builtinSound: state.notify.builtinSound,
    customSoundId: state.notify.customSoundId,
    system: SYSTEM_SOUNDS.map((item) => ({ ...item })),
    custom: sounds.filter((item) => !item.builtin).map((item) => ({ ...item })),
  }),
  addSound(name: string): SoundEntry[] {
    const base = name.split(/[\\/]/).pop() || "mock-sound.wav";
    const dot = base.lastIndexOf(".");
    const stem = dot > 0 ? base.slice(0, dot) : base;
    const ext = dot > 0 ? base.slice(dot) : "";
    let id = base;
    let index = 2;
    while (sounds.some((item) => item.id === id)) {
      id = `${stem}-${index}${ext}`;
      index += 1;
    }
    sounds.push({ id, title: stem, builtin: false });
    return this.sounds();
  },
  deleteSound(id: string): SoundEntry[] {
    const index = sounds.findIndex((item) => item.id === id);
    if (index >= 0) sounds.splice(index, 1);
    return this.sounds();
  },
  previewSound: (_id: string) => true,
  previewEvent: (_event: string) => true,
  pickDirectory: (): string => {
    dirCursor = (dirCursor + 1) % DIR_POOL.length;
    return DIR_POOL[dirCursor];
  },
};
