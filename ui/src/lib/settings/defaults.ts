/// 默认值：逐字照抄 `crates/yilan-core/src/settings2/` 各段 `Default` 实现。
/// UI 不在这里发明默认值；归一与夹紧仍在 core 的 normalized()。
/// 标注默认色 #FF3B30 / 字体族 system 与 Rust features.rs 的 Default 一致（INT-11）。
import { EVENTS } from "./events.ts";
import type { NotifySettings, SectionId, Settings } from "./types";

/// 菜单栏指标 id 与 core `MetricId::ALL` 一致（17 项，顺序即 ALL 顺序）。
export const METRICS = [
  { id: "downlink", label: "下载速度" },
  { id: "uplink", label: "上传速度" },
  { id: "todayTotal", label: "今日总量" },
  { id: "weekTotal", label: "本周总量" },
  { id: "cpu", label: "CPU" },
  { id: "gpu", label: "GPU" },
  { id: "memory", label: "内存" },
  { id: "pressure", label: "内存压力" },
  { id: "disk", label: "磁盘空闲" },
  { id: "temp", label: "SoC 温度" },
  { id: "power", label: "功耗" },
  { id: "wifi", label: "Wi-Fi" },
  { id: "battery", label: "电池" },
  { id: "load", label: "负载" },
  { id: "tokenToday", label: "Token 今日" },
  { id: "token7d", label: "Token 7 日" },
  { id: "cacheHitRate", label: "缓存命中" },
];

/// 每指标模板上限：与 core `menubar::METRIC_TEMPLATE_MAX_CHARS` 一致（64 个 Unicode 字符）；超长 core 整条丢弃。
export const MENU_TEMPLATE_MAX_CHARS = 64;

/// sparkline 指标选择：`none` = 不叠加火花线（默认）；其余 17 项按指标 id 画真实序列。
export const SPARKLINE_OPTIONS = [
  { id: "none", title: "关（不叠加）" },
  ...METRICS.map((metric) => ({ id: metric.id, title: metric.label })),
];

/// core 的 DEFAULT_PANEL_TABS（页签栏四项）：网络 / 额度 / Token / 系统。
/// 剪贴板与截图不上页签栏：托盘「剪贴板…」打开独立弹窗，热键唤起覆盖层，不再经 ?tab= 深链。
/// 深链校验仍兼容隐藏页（见 HIDDEN_PANEL_TAB_IDS），只是它们不进顺序设置。
/// 三处同步：core general.rs / core keys/table.rs / 这里。
export const PANEL_TABS = [
  { id: "network", label: "网络" },
  { id: "billing", label: "额度" },
  { id: "token", label: "Token" },
  { id: "system", label: "系统" },
];

/// 不上页签栏、但仍是合法 ?tab= 深链的页面（托盘菜单 / 全局热键 / 剪贴板热键唤起用）。
export const HIDDEN_PANEL_TAB_IDS = ["clipboard", "snip"] as const;

/// 额度 provider（与 yilan-billing KINDS 16 家一致，id 即 instance id 前缀）。
export const BILLING_KINDS = [
  { id: "claude", title: "Claude" },
  { id: "codex", title: "Codex" },
  { id: "cursor", title: "Cursor" },
  { id: "deepseek", title: "DeepSeek" },
  { id: "moonshot", title: "Moonshot / Kimi" },
  { id: "openrouter", title: "OpenRouter" },
  { id: "ollama", title: "Ollama" },
  { id: "open-design", title: "Open Design" },
  { id: "opencode-go", title: "OpenCode Go" },
  { id: "copilot", title: "GitHub Copilot" },
  { id: "gemini", title: "Gemini (Antigravity)" },
  { id: "zai", title: "Z.ai" },
  { id: "grok", title: "Grok" },
  { id: "amp", title: "Amp" },
  { id: "devin", title: "Devin" },
  { id: "muse", title: "Muse Code" },
];

export const PANEL_ITEMS = [
  { id: "cpu", label: "CPU" },
  { id: "gpu", label: "GPU" },
  { id: "memory", label: "内存" },
  { id: "disk", label: "磁盘" },
  { id: "thermal", label: "温度" },
];

export const TOKEN_SOURCES = [
  { id: "dsh", label: "DSH", enabled: true },
  { id: "claude-code", label: "Claude Code", enabled: true },
  { id: "codex", label: "Codex", enabled: true },
  { id: "opencode", label: "OpenCode", enabled: true },
  { id: "gemini", label: "Gemini CLI", enabled: true },
  { id: "copilot", label: "GitHub Copilot CLI", enabled: true },
  { id: "openclaw", label: "OpenClaw", enabled: true },
];

function defaultNotify(): NotifySettings {
  const notify = {
    inAppVolume: 1,
    builtinSound: "tink",
    customSoundId: "",
    /// core 的 SystemAlertRules::default()：CPU 90% / 内存 90% / 磁盘剩余 10% / 温度 95℃，
    /// 持续 10s，冷却 300s；M16.4 的 4 条新指标（gpuUsage / memoryPressure / networkDown /
    /// smartStatus）默认关，阈值 / 回差见 docs/m16/m164-extra-alerts.md §1。
    systemAlertRules: {
      cpu: { threshold: 90, sustain: 10_000, enabled: true, recover: 0, cooldown: 0 },
      memory: { threshold: 90, sustain: 10_000, enabled: true, recover: 0, cooldown: 0 },
      diskFree: { threshold: 10, sustain: 10_000, enabled: true, recover: 0, cooldown: 0 },
      thermal: { threshold: 95, sustain: 10_000, enabled: true, recover: 0, cooldown: 0 },
      swap: { threshold: 80, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 },
      battery: { threshold: 20, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 },
      gpuTemp: { threshold: 95, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 },
      fanRpm: { threshold: 100, sustain: 10_000, enabled: false, recover: 100, cooldown: 0 },
      gpuUsage: { threshold: 90, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 },
      memoryPressure: { threshold: 80, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 },
      networkDown: { threshold: 1, sustain: 10_000, enabled: false, recover: 0, cooldown: 0 },
      smartStatus: { threshold: 1, sustain: 10_000, enabled: false, recover: 0, cooldown: 0 },
      cooldown: 300_000,
    },
  } as NotifySettings;
  for (const event of EVENTS) notify[event.id] = { ...event.defaults };
  return notify;
}

export function defaultSettings(): Settings {
  return {
    version: 2,
    general: { launchAtStartup: false, onboardingCompleted: false },
    appearance: { theme: "apple", glassOverride: true, renderTier: "standard" },
    menuBar: {
      template: "default",
      density: "compact",
      unitStyle: "short",
      labelStyle: "full",
      layout: "singleLine",
      customLabels: {},
      metricTemplates: {},
      sparklineMetric: "none",
      metrics: ["downlink", "uplink", "todayTotal", "weekTotal"],
    },
    display: { numberUnitStyle: "automatic" },
    settings: { order: { panelTabs: PANEL_TABS.map((tab) => tab.id), menuBar: { metrics: ["downlink", "uplink", "todayTotal", "weekTotal"] } } },
    scroll: { smoothing: { enabled: false, speedGain: 1, duration: 300, minStep: 0.5, reverse: false } },
    clipboard: {
      hotkey: { modifiers: ["alt", "meta"], key: "v" },
      panelPosition: "cursorScreen",
      panelHeight: 620,
      panelHeightLayout: "standard",
      quickPasteEnabled: true,
      paused: false,
      pausedUntil: 0,
      captureMode: "polling",
      imageOCREnabled: true,
      maxItems: 500,
      retentionDays: 30,
      maxBytes: 100 * 1024 * 1024,
      ignoredBundleIDs: [],
      sortMode: "lastCopiedAt",
      pinTo: "top",
      ignoredPatterns: [],
      quickModeEnabled: true,
      showSpecialSymbols: true,
      linkPreviewEnabled: true,
      lockEnabled: false,
      lockTimeoutSecs: 300,
      pasteKeepOpen: false,
    },
    panel: { lastPosition: "0.5,0.5" },
    snip: {
      hotkey: {
        region: "ctrl+shift+s",
        window: "ctrl+shift+w",
        fullScreen: "ctrl+shift+f",
        scroll: "ctrl+shift+l",
        ocr: "ctrl+shift+o",
        pin: "ctrl+shift+p",
      },
      autoSaveAfterCopy: false,
      afterCapture: { action: "saveAndCopy", openWith: "", showQuickActions: true },
      saveFormat: "png",
      jpegQuality: 0.9,
      quickSaveDirectoryPath: "~/Pictures/Yilan",
      annotation: { color: "#FF3B30", lineWidth: 3, dashed: false, fontSize: 14, bold: false, fontFamily: "system", mosaicBlock: 12, blurRadius: 8 },
      scrollAdjustEnabled: true,
      scrollMode: "auto",
      scrollMaxHeight: 32768,
      pinDefaultAlpha: 1,
      pinRecoverableCount: 1,
      pinDisplayImageFiles: true,
      ocrPinResult: false,
      toolbar: { showHints: true, position: "bottom", pinned: false, actions: [], order: [], hidden: [] },
      namingTemplate: "Snipaste_{date}_{time}",
      outputPreset: "none",
      outputBackground: "#F2F2F7",
      historyLimit: 20,
    },
    transfer: {
      receiveDirectoryPath: "~/Downloads/局域网互传",
      autoAccept: { enabled: false, minutes: 10, windowStart: 0, sizeThresholdMB: 0 },
    },
    token: {
      autoIndex: { enabled: true, interval: 60000 },
      selectedSource: "all",
      source: {
        dsh: { enabled: true, rootPath: "" },
        "claude-code": { enabled: true, rootPath: "" },
        codex: { enabled: true, rootPath: "" },
        opencode: { enabled: true, rootPath: "" },
        gemini: { enabled: true, rootPath: "" },
        copilot: { enabled: true, rootPath: "" },
        openclaw: { enabled: true, rootPath: "" },
      },
    },
    harness: { sessionsRootPath: "" },
    billing: {
      alerts: { enabled: true, reset: { enabled: true }, recovery: { enabled: true, minPercent: 10 }, recoveredKinds: [] },
      enabled: {},
      instances: [],
    },
    notify: defaultNotify(),
    systemMonitor: {
      panel: { cpu: true, gpu: true, memory: true, disk: true, thermal: true },
      menuBar: { showsCPU: false },
      sampleInterval: 1000,
      historyRetentionDays: 7,
      sensorHistoryEnabled: true,
      processNet: { enabled: true, intervalSecs: 5 },
    },
    update: { autoInstall: false, lastCheckAt: 0 },
    migration: { legacyPreferences: "", fromSqlite: false, lastError: null },
  };
}

export function cloneSettings(settings: Settings): Settings {
  return JSON.parse(JSON.stringify(settings)) as Settings;
}

/// UI 分类 → `settings_reset_section` 的 core section 名（core 只有 10 个段）。
export function coreSectionOf(section: SectionId): string {
  switch (section) {
    case "providers":
      return "billing";
    case "capture":
      return "snip";
    case "notifications":
      return "notify";
    case "system":
    case "permissions":
      return "systemMonitor";
    case "about":
      return "update";
    default:
      return section;
  }
}

export function resetSection(settings: Settings, section: SectionId): Settings {
  const defaults = defaultSettings();
  const key = (section === "providers" ? "billing" : section === "capture" ? "snip" : section === "notifications" ? "notify" : section === "system" || section === "permissions" ? "systemMonitor" : section === "about" ? "update" : section) as keyof Settings;
  const next = { ...settings, [key]: defaults[key] };
  // 与 core section_roots(Clipboard) 对齐：剪贴板页恢复默认一并重置面板最后位置。
  return section === "clipboard" ? { ...next, panel: defaults.panel } : next;
}
