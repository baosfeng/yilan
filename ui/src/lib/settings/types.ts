/// 设置模型镜像：逐字照抄 `crates/yilan-core/src/settings2/` 的 `SettingsV2`（serde camelCase）。
/// 只描述形状，不做归一（归一在 core 的 normalized()）。写入口只有 settings_patch。

export type SectionId =
  | "general"
  | "appearance"
  | "providers"
  | "clipboard"
  | "capture"
  | "transfer"
  | "notifications"
  | "token"
  | "system"
  | "permissions"
  | "about";

export interface Hotkey {
  modifiers: string[];
  key: string;
}

export type Theme = "apple" | "graphite" | "cream" | "system" | "light" | "dark";
export type RenderTier = "low" | "standard" | "high";
export type NumberUnitStyle = "automatic" | "short" | "full";
export type CaptureMode = "polling" | "on_demand";
export type PanelPosition = "cursorScreen" | "mainScreen" | "activeWindow" | "lastPosition";
/// 置顶项（收藏）排最前 / 排最后（M16.4 · G13）。
export type ClipPinTo = "top" | "bottom";
export type PanelHeightLayout = "standard" | "compact" | "tall";
export type SaveFormat = "png" | "jpeg";
export type ToolbarPosition = "top" | "bottom" | "left" | "right";

export interface GeneralSettings {
  launchAtStartup: boolean;
  /// M24 · D5：首次使用引导已完成 / 跳过的标记（默认 false）。
  onboardingCompleted: boolean;
}

export interface AppearanceSettings {
  theme: Theme;
  glassOverride: boolean;
  renderTier: RenderTier;
}

/// 菜单栏样式档（契约 §2 第 4–9 行）；`metrics` 即勾选 + 顺序的同一份数组。
export interface MenuBarSettings {
  template: string;
  density: string;
  unitStyle: string;
  labelStyle: string;
  layout: string;
  customLabels: Record<string, string>;
  /// M16.4 · S8：每指标模板（metricId -> 白名单占位符模板串）；空串/未知/超长由 core 归一化丢弃。
  metricTemplates: Record<string, string>;
  /// M16.4 · S8 / M19：托盘 sparkline 指标（`none` 不叠加，或 17 指标 id；旧值 `auto` 加载归一为 `none`）。
  sparklineMetric: string;
  metrics: string[];
}

export interface DisplaySettings {
  numberUnitStyle: NumberUnitStyle;
}

export interface OrderLists {
  panelTabs: string[];
  menuBar: { metrics: string[] };
}

export interface OrderSettings {
  order: OrderLists;
}

export interface SmoothingSettings {
  enabled: boolean;
  speedGain: number;
  /// 缓动时长（毫秒），core 字段名就是 `duration`。
  duration: number;
  minStep: number;
  reverse: boolean;
}

export interface ScrollSettings {
  smoothing: SmoothingSettings;
}

export interface ClipboardSettings {
  hotkey: Hotkey;
  panelPosition: PanelPosition;
  panelHeight: number;
  panelHeightLayout: PanelHeightLayout;
  quickPasteEnabled: boolean;
  paused: boolean;
  /// 运行态：暂停到什么时候（毫秒）；不参与迁移。
  pausedUntil: number;
  captureMode: CaptureMode;
  imageOCREnabled: boolean;
  maxItems: number;
  retentionDays: number;
  maxBytes: number;
  ignoredBundleIDs: string[];
  /// M16.2 · G3：排序模式（默认 lastCopiedAt）。
  sortMode: "lastCopiedAt" | "firstCopiedAt" | "numberOfCopies";
  /// M16.4 · G13：置顶项（收藏）位置（默认 top）。
  pinTo: ClipPinTo;
  /// M16.2 · G4：忽略内容正则（默认 []）。
  ignoredPatterns: string[];
  /// M16.2 · G2：Quick Mode（默认 true）。
  quickModeEnabled: boolean;
  /// M16.2 · G14：特殊符号显示（默认 true）。
  showSpecialSymbols: boolean;
  /// M16.4 · G6：链接视觉预览（默认 true）。
  linkPreviewEnabled: boolean;
  /// M16.4 · G9 阶段 A：口令锁屏开关（默认 false）。
  lockEnabled: boolean;
  /// M16.4 · G9 阶段 A：空闲自动锁定秒数（默认 300，30–3600）。
  lockTimeoutSecs: number;
  /// M24 · D7：粘贴后保持弹窗打开（默认 false）。
  pasteKeepOpen: boolean;
}

/// 面板最后位置（M16.4 · G13）：`panel.lastPosition`。
export interface PanelSettings {
  lastPosition: string;
}

/// 截图热键在 core 里是 accelerator 字符串（如 `ctrl+shift+s`），不是 Hotkey 结构。
export interface SnipHotkeys {
  region: string;
  window: string;
  fullScreen: string;
  scroll: string;
  ocr: string;
  pin: string;
}

export interface AnnotationSettings {
  color: string;
  lineWidth: number;
  dashed: boolean;
  fontSize: number;
  bold: boolean;
  fontFamily: string;
  mosaicBlock: number;
  blurRadius: number;
}

export interface ToolbarSettings {
  showHints: boolean;
  position: ToolbarPosition;
  pinned: boolean;
  actions: string[];
  order: string[];
  hidden: string[];
}

export type OutputPreset = "none" | "padding" | "rounded" | "shadow" | "card";
/** M16.4 长截图模式：自动 / 手动（Enter 完成）/ 向上。 */
export type ScrollMode = "auto" | "manual" | "up";

export interface SnipSettings {
  hotkey: SnipHotkeys;
  autoSaveAfterCopy: boolean;
  saveFormat: SaveFormat;
  jpegQuality: number;
  quickSaveDirectoryPath: string;
  annotation: AnnotationSettings;
  scrollAdjustEnabled: boolean;
  /** M16.4：长截图模式 auto / manual / up，默认 auto。 */
  scrollMode: ScrollMode;
  /** M16.4：长截图最大高度（像素），32768..=400000，默认 32768。 */
  scrollMaxHeight: number;
  pinDefaultAlpha: number;
  pinRecoverableCount: number;
  pinDisplayImageFiles: boolean;
  ocrPinResult: boolean;
  toolbar: ToolbarSettings;
  /** M11.5：命名模板（{date} {time} {datetime} {timestamp} {seq} 等）。 */
  namingTemplate: string;
  /** M11.5：输出增强预设 none / padding / rounded / shadow / card。 */
  outputPreset: OutputPreset;
  /** M11.5：输出背景色 #RRGGBB。 */
  outputBackground: string;
  /** M11.5：最近截图历史条数 1–20。 */
  historyLimit: number;
  /** M16.4：提交后动作 / 快速动作条配置（snip.afterCapture.*）。 */
  afterCapture: AfterCaptureSettings;
}

/** 默认确认（Enter /「完成」/ ⌘F）提交后做什么。 */
export type AfterCaptureAction = "saveAndCopy" | "copyOnly" | "saveOnly";

export interface AfterCaptureSettings {
  /** saveAndCopy（默认）/ copyOnly / saveOnly。 */
  action: AfterCaptureAction;
  /** 用配置 App 打开：App 名称或 bundle id；空 = 未配置。 */
  openWith: string;
  /** 提交后覆盖层是否停留显示快速动作条（默认 false：仍自动关闭）。 */
  showQuickActions: boolean;
}

export interface TransferSettings {
  receiveDirectoryPath: string;
  autoAccept: {
    enabled: boolean;
    minutes: number;
    windowStart: number;
    sizeThresholdMB: number;
  };
}

export interface TokenSettings {
  autoIndex: { enabled: boolean; interval: number };
  selectedSource: string;
  source: Record<string, { enabled: boolean; rootPath: string }>;
  /// 仅 DEV mock 的旧形状保留；真实后端顶层键是 `Settings.harness.sessionsRootPath`。
  harness?: HarnessSettings;
}

export interface HarnessSettings {
  sessionsRootPath: string;
}

export interface BillingAlerts {
  enabled: boolean;
  reset: { enabled: boolean };
  recovery: { enabled: boolean; minPercent: number };
  recoveredKinds: string[];
}

export interface BillingInstanceRef {
  id: string;
  provider: string;
}

export interface BillingSettings {
  alerts: BillingAlerts;
  /// `billing.enabled.<instance>`：只影响查询与展示，凭据保留。
  enabled: Record<string, boolean>;
  instances: BillingInstanceRef[];
}

export type NotifyEventId =
  | "billingAlert"
  | "billingWindowReset"
  | "billingRecovery"
  | "snipCaptured"
  | "clipboardAction"
  | "transferFinished"
  | "panelToggle"
  | "systemAlert";

/// 事件偏好：字段缺省表示「跟随事件默认」（core 的 EventConfig 是 Option）。
export interface NotifyEventConfig {
  enabled?: boolean;
  sound?: string;
  presentation?: string;
  haptic?: string;
}

/// 单条系统告警规则：阈值（% / ℃ / RPM）+ 持续时长（毫秒）+ 开关 + 回差 + 独立冷却（0 = 沿用全局）。
export interface AlertThreshold {
  threshold: number;
  sustain: number;
  enabled: boolean;
  recover: number;
  cooldown: number;
}

/// `notify.systemAlertRules.*`（core 的 SystemAlertRules）。
export interface SystemAlertRules {
  cpu: AlertThreshold;
  memory: AlertThreshold;
  diskFree: AlertThreshold;
  thermal: AlertThreshold;
  swap: AlertThreshold;
  battery: AlertThreshold;
  gpuTemp: AlertThreshold;
  fanRpm: AlertThreshold;
  gpuUsage: AlertThreshold;
  memoryPressure: AlertThreshold;
  networkDown: AlertThreshold;
  smartStatus: AlertThreshold;
  /// 两条告警的最小间隔（毫秒）
  cooldown: number;
}

/// 事件键在 JSON 里就摊在 notify 根上（core 用 `#[serde(flatten)]`）。
export interface NotifySettings {
  inAppVolume: number;
  /// `notify.builtinSound`：14 个系统音 id 之一（默认 tink）。
  builtinSound: string;
  /// `notify.customSoundId`：音效库自定义文件名；空 = 自动取库内第一个。
  customSoundId: string;
  billingAlert?: NotifyEventConfig;
  billingWindowReset?: NotifyEventConfig;
  billingRecovery?: NotifyEventConfig;
  snipCaptured?: NotifyEventConfig;
  clipboardAction?: NotifyEventConfig;
  transferFinished?: NotifyEventConfig;
  panelToggle?: NotifyEventConfig;
  systemAlert?: NotifyEventConfig;
  systemAlertRules: SystemAlertRules;
}

export interface ProcessNetSettings {
  /// 进程级网络探针开关（systemMonitor.processNet.enabled）：关闭不起 nettop、不写历史。
  enabled: boolean;
  /// 采样间隔（秒，默认 5，读时 clamp 3..=60）。
  intervalSecs: number;
}

export interface SystemMonitorSettings {
  panel: { cpu: boolean; gpu: boolean; memory: boolean; disk: boolean; thermal: boolean };
  /// JSON 键就是 showsCPU（core 上挂了 rename）。
  menuBar: { showsCPU: boolean };
  sampleInterval: number;
  /// 历史保留期（天，7/14/30，默认 7，读时 clamp 7..=30）。
  historyRetentionDays: number;
  /// 传感器历史采样开关（M16.4）：默认开；只控制 10s 温度 / 风扇采样，不影响查询。
  sensorHistoryEnabled: boolean;
  /// 进程级网络历史（M16.4）。
  processNet: ProcessNetSettings;
}

export interface UpdateSettings {
  autoInstall: boolean;
  /// 运行态：上次检查时间（毫秒），0 = 从未。
  lastCheckAt: number;
}

export interface MigrationState {
  legacyPreferences: string;
  fromSqlite: boolean;
  lastError: string | null;
}

export interface Settings {
  version: number;
  general: GeneralSettings;
  appearance: AppearanceSettings;
  menuBar: MenuBarSettings;
  display: DisplaySettings;
  settings: OrderSettings;
  scroll: ScrollSettings;
  clipboard: ClipboardSettings;
  /// M16.4 · G13：面板最后位置（归一化 "x,y"，相对所在屏的面板中心比例）。
  panel: PanelSettings;
  snip: SnipSettings;
  transfer: TransferSettings;
  token: TokenSettings;
  /// 顶层键 `harness.sessionsRootPath`（与 token 段并列，契约第 68 行）。
  harness?: HarnessSettings;
  billing: BillingSettings;
  notify: NotifySettings;
  systemMonitor: SystemMonitorSettings;
  update: UpdateSettings;
  migration: MigrationState;
}

/// patch 只带要改的叶子；数组整体替换（顺序即语义），对象逐层合并。
export type DeepPartial<T> = {
  [K in keyof T]?: T[K] extends unknown[] ? T[K] : T[K] extends object ? DeepPartial<T[K]> : T[K];
};

export type PermissionKind = "screen_recording" | "accessibility" | "clipboard" | "notifications" | "autostart" | "full_disk";
export type PermissionStatus = "granted" | "denied" | "unknown" | "not_applicable";

export interface PermissionState {
  kind: PermissionKind;
  state: PermissionStatus;
  actionable: boolean;
  deepLink: string | null;
  /// 拿不到 / 降级原因（如自启登记失败）；正常为空。
  detail?: string | null;
}

/// `system_permission_request` 的结果：`requested` 表示本次确实调用了系统原生申请入口。
export interface PermissionRequestResult {
  kind: PermissionKind;
  requested: boolean;
  state: PermissionStatus;
}

/// 解压工具状态：Token 索引器用内嵌 libzstd，不依赖外部命令。
export interface DecompressorInfo {
  name: string;
  available: boolean;
  detail: string;
}

/// 一个 Token 数据源的会话目录（与索引线程同一份 roots）。
export interface TokenSourceDir {
  id: string;
  label: string;
  dir: string;
  present: boolean;
}

/// Token 设置页的运行时数据（`token_settings_overview` 命令，camelCase）。
export interface TokenSettingsOverview {
  sources: TokenSourceDir[];
  available: boolean;
  error: string | null;
  indexing: boolean;
  indexedFiles: number;
  totalFiles: number;
  eventCount: number;
  lastScanMs: number | null;
  decompressor: DecompressorInfo;
}

export interface AboutInfo {
  version: string;
  build: string;
  repo: string;
}

/// 更新源（GitHub Releases）的最新正式发布（`update_check` 命令，camelCase）。
export interface UpdateRelease {
  /// 规范化版本号（无前缀 v）。
  version: string;
  tag: string;
  /// 发布页地址，只接受 GitHub HTTPS。
  url: string;
  /// ISO 8601；缺失为空串。
  publishedAt: string;
  /// 发布说明正文；缺失为空串。
  notes: string;
}

/// 一次更新检查的结果；`latest` 为 null 表示更新源暂无已发布版本。
export interface UpdateCheckResult {
  current: string;
  latest: UpdateRelease | null;
  available: boolean;
}

/// 额度实例的运行态（凭据与刷新不在 settings.json，由命令提供）。
export interface ProviderRow {
  id: string;
  provider: string;
  title: string;
  configured: boolean;
  intervalSec: number;
  lastRefreshAt: number | null;
}

export interface ClipStorage {
  itemCount: number;
  capacityBytes: number;
  usedBytes: number;
  imageDirBytes: number;
  clipboardAccess: "ok" | "denied" | "unknown";
  accessibility: boolean;
  /// 剪贴板呼出热键是否注册成功（ClipStatus.hotkey_available）。
  hotkeyAvailable: boolean;
  /// ok / occupied / duplicate / invalid / unsupported；空串 = 后端未回传。
  hotkeyState: string;
  /// 未注册原因；ok 时为 null。
  hotkeyReason: string | null;
}

/// 截图热键的注册结果（`snip_hotkeys_status` / `snip_hotkeys_sync` 与 `yilan://snip-hotkeys` 事件载荷）。
export interface SnipHotkeyStatus {
  action: string;
  label: string;
  chord: string;
  display: string;
  /// ok / invalid / duplicate / occupied / unsupported
  state: string;
  detail?: string | null;
  implemented: boolean;
  note?: string | null;
}

export interface SoundEntry {
  id: string;
  title: string;
  builtin: boolean;
}

/// `notify_sound_catalog` 返回：当前音色设置 + 14 条系统音 + 自定义文件。
export interface SoundCatalog {
  builtinSound: string;
  customSoundId: string;
  system: SoundEntry[];
  custom: SoundEntry[];
}
