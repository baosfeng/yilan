//! 设置键表：契约 §2 展开后的具体键，一条键一行（键表即规格）。
//!
//! 顺序即契约 §2 的阅读顺序。新增键必须同时登记到 `rows.rs` 的对应行，
//! 否则 `keys/tests.rs` 的逐行核对会红。

use super::{
    b, e, f, file, fpct, fratio, i, ibytes, ims, l, m, runtime as rt, secret, t, KeyDef, ABOUT,
    APP, BILL, CLIP, GEN, NOTE, SNIP, SYS, TOK, XFER,
};

// 枚举白名单：与各分段的归一化常量保持一致（归一化层是执行者，这里是规格）。
const NUMBER_UNITS: &[&str] = &["automatic", "short", "full"];
const TEMPLATES: &[&str] = &["default", "minimal", "custom"];
const DENSITIES: &[&str] = &["compact", "comfortable", "spacious"];
const SPARKLINE_METRICS: &[&str] = &crate::menubar::SPARKLINE_SELECTIONS;
const UNIT_STYLES: &[&str] = &["short", "full"];
const LABEL_STYLES: &[&str] = &["full", "compact", "hidden"];
const LAYOUTS: &[&str] = &["singleLine", "twoLine"];
const THEMES: &[&str] = &["apple", "graphite", "cream", "system", "light", "dark"];
const RENDER_TIERS: &[&str] = &["low", "standard", "high"];
const PANEL_POSITIONS: &[&str] = &["cursorScreen", "mainScreen", "activeWindow"];
const PANEL_LAYOUTS: &[&str] = &["standard", "compact", "tall"];
const CAPTURE_MODES: &[&str] = &["polling", "on_demand"];
const SAVE_FORMATS: &[&str] = &["png", "jpeg"];
const SCROLL_MODES: &[&str] = &["auto", "manual", "up"];
const TOOLBAR_POSITIONS: &[&str] = &["top", "bottom", "left", "right"];
const OUTPUT_PRESETS: &[&str] = &["none", "padding", "rounded", "shadow", "card"];
const AFTER_CAPTURE_ACTIONS: &[&str] = &["saveAndCopy", "copyOnly", "saveOnly"];
const DEFAULT_NAMING_TEMPLATE: &str = "Snipaste_{date}_{time}";
const DEFAULT_OUTPUT_BACKGROUND: &str = "#F2F2F7";
const SOUNDS: &[&str] = &["builtin", "custom"];
const PRESENTATIONS: &[&str] = &["banner", "bannerSound", "sound", "none"];
const HAPTICS: &[&str] = &["off", "standard"];
const TOKEN_SOURCES: &[&str] = &[
    "all",
    "dsh",
    "claude-code",
    "codex",
    "opencode",
    "gemini",
    "copilot",
    "openclaw",
];

pub(super) const DEFAULT_METRICS: &[&str] = &["downlink", "uplink", "todayTotal", "weekTotal"];
pub(super) const DEFAULT_PANEL_TABS: &[&str] =
    &["network", "clipboard", "snip", "billing", "token", "system"];
pub(super) const CLIPBOARD_MODIFIERS: &[&str] = &["alt", "meta"];
pub(super) const EMPTY: &[&str] = &[];
pub(super) const SORT_MODES: &[&str] = &["lastCopiedAt", "firstCopiedAt", "numberOfCopies"];

pub const KEYS: &[KeyDef] = &[
    // 1–3 通用
    b("launchAtStartup", false, GEN, 1),
    b("billing.alerts.enabled", true, BILL, 2),
    e("display.numberUnitStyle", NUMBER_UNITS, "automatic", GEN, 3),
    // 4–10 菜单栏样式与勾选
    e("menuBar.template", TEMPLATES, "default", GEN, 4),
    e("menuBar.density", DENSITIES, "compact", GEN, 5),
    e("menuBar.unitStyle", UNIT_STYLES, "short", GEN, 6),
    e("menuBar.labelStyle", LABEL_STYLES, "full", GEN, 7),
    e("menuBar.layout", LAYOUTS, "singleLine", GEN, 8),
    m("menuBar.customLabels", GEN, 9),
    m("menuBar.metricTemplates", GEN, 9),
    // 85 菜单栏 sparkline 指标（M16.4）：auto + 17 指标，默认 auto = 旧逻辑
    e(
        "menuBar.sparklineMetric",
        SPARKLINE_METRICS,
        "auto",
        GEN,
        85,
    ),
    l("menuBar.metrics", DEFAULT_METRICS, GEN, 10),
    l("settings.order.menuBar.metrics", DEFAULT_METRICS, GEN, 10),
    l("settings.order.panelTabs", DEFAULT_PANEL_TABS, GEN, 11),
    // 13 平滑滚动
    b("scroll.smoothing.enabled", false, GEN, 13),
    fratio("scroll.smoothing.speedGain", 1.0, 0.1, 10.0, GEN, 13),
    ims("scroll.smoothing.duration", 300, 0, 2_000, GEN, 13),
    f("scroll.smoothing.minStep", 0.5, 0.0, 100.0, GEN, 13),
    b("scroll.smoothing.reverse", false, GEN, 13),
    // 14 面板展开收起事件行
    b("notify.panelToggle.enabled", false, NOTE, 14),
    e("notify.panelToggle.sound", SOUNDS, "builtin", NOTE, 14),
    e(
        "notify.panelToggle.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        14,
    ),
    e("notify.panelToggle.haptic", HAPTICS, "off", NOTE, 14),
    // 15–17 外观
    e("appearance.theme", THEMES, "apple", APP, 15),
    b("appearance.glassOverride", true, APP, 16),
    e("appearance.renderTier", RENDER_TIERS, "standard", APP, 17),
    // 18–20 额度实例
    b("billing.enabled.<instance>", true, BILL, 18),
    secret("billing.credential.<instance>", BILL, 19),
    l("billing.instances", EMPTY, BILL, 20),
    // 22–25 额度提醒（21 为只读刷新节奏，无键）
    b("notify.billingAlert.enabled", true, NOTE, 22),
    e("notify.billingAlert.sound", SOUNDS, "builtin", NOTE, 22),
    e(
        "notify.billingAlert.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        22,
    ),
    e("notify.billingAlert.haptic", HAPTICS, "off", NOTE, 22),
    b("billing.alerts.reset.enabled", true, BILL, 23),
    b("notify.billingWindowReset.enabled", true, NOTE, 23),
    e(
        "notify.billingWindowReset.sound",
        SOUNDS,
        "builtin",
        NOTE,
        23,
    ),
    e(
        "notify.billingWindowReset.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        23,
    ),
    e("notify.billingWindowReset.haptic", HAPTICS, "off", NOTE, 23),
    b("billing.alerts.recovery.enabled", true, BILL, 24),
    b("notify.billingRecovery.enabled", true, NOTE, 24),
    e("notify.billingRecovery.sound", SOUNDS, "builtin", NOTE, 24),
    e(
        "notify.billingRecovery.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        24,
    ),
    e("notify.billingRecovery.haptic", HAPTICS, "off", NOTE, 24),
    fpct(
        "billing.alerts.recovery.minPercent",
        10.0,
        1.0,
        50.0,
        BILL,
        25,
    ),
    // 26–36 剪贴板
    l("clipboard.hotkey.modifiers", CLIPBOARD_MODIFIERS, CLIP, 26),
    t("clipboard.hotkey.key", "v", CLIP, 26),
    e(
        "clipboard.panelPosition",
        PANEL_POSITIONS,
        "cursorScreen",
        CLIP,
        27,
    ),
    i("clipboard.panelHeight", 620, 200, 2_000, CLIP, 28),
    e(
        "clipboard.panelHeightLayout",
        PANEL_LAYOUTS,
        "standard",
        CLIP,
        28,
    ),
    b("clipboard.quickPasteEnabled", true, CLIP, 29),
    b("clipboard.paused", false, CLIP, 30),
    rt(f("clipboard.pausedUntil", 0.0, 0.0, f64::MAX, CLIP, 30)),
    e("clipboard.captureMode", CAPTURE_MODES, "polling", CLIP, 31),
    b("clipboard.imageOCREnabled", true, CLIP, 32),
    i("clipboard.maxItems", 500, 1, 10_000, CLIP, 33),
    i("clipboard.retentionDays", 30, 1, 3_650, CLIP, 34),
    l("clipboard.ignoredBundleIDs", EMPTY, CLIP, 35),
    ibytes("clipboard.maxBytes", 104_857_600, 0, i64::MAX, CLIP, 36),
    // 79 剪贴板体验包（M16.2）
    e("clipboard.sortMode", SORT_MODES, "lastCopiedAt", CLIP, 79),
    l("clipboard.ignoredPatterns", EMPTY, CLIP, 79),
    b("clipboard.quickModeEnabled", true, CLIP, 79),
    b("clipboard.showSpecialSymbols", true, CLIP, 79),
    // 81 剪贴板链接预览与口令锁（M16.4）
    b("clipboard.linkPreviewEnabled", true, CLIP, 81),
    b("clipboard.lockEnabled", false, CLIP, 81),
    i("clipboard.lockTimeoutSecs", 300, 30, 3_600, CLIP, 81),
    // 38 剪贴板动作事件行
    b("notify.clipboardAction.enabled", false, NOTE, 38),
    e("notify.clipboardAction.sound", SOUNDS, "builtin", NOTE, 38),
    e(
        "notify.clipboardAction.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        38,
    ),
    e(
        "notify.clipboardAction.haptic",
        HAPTICS,
        "standard",
        NOTE,
        38,
    ),
    // 39–50 截图
    t("snip.hotkey.region", "ctrl+shift+s", SNIP, 39),
    t("snip.hotkey.window", "ctrl+shift+w", SNIP, 39),
    t("snip.hotkey.fullScreen", "ctrl+shift+f", SNIP, 39),
    t("snip.hotkey.scroll", "ctrl+shift+l", SNIP, 39),
    t("snip.hotkey.ocr", "ctrl+shift+o", SNIP, 39),
    t("snip.hotkey.pin", "ctrl+shift+p", SNIP, 39),
    b("snip.autoSaveAfterCopy", false, SNIP, 40),
    e("snip.saveFormat", SAVE_FORMATS, "png", SNIP, 41),
    fratio("snip.jpegQuality", 0.9, 0.3, 1.0, SNIP, 42),
    t("snip.quickSaveDirectoryPath", "~/Pictures/Yilan", SNIP, 43),
    t("snip.annotation.color", "#FF3B30", SNIP, 44),
    f("snip.annotation.lineWidth", 3.0, 1.0, 20.0, SNIP, 44),
    b("snip.annotation.dashed", false, SNIP, 44),
    f("snip.annotation.fontSize", 14.0, 8.0, 96.0, SNIP, 44),
    b("snip.annotation.bold", false, SNIP, 44),
    t("snip.annotation.fontFamily", "system", SNIP, 44),
    i("snip.annotation.mosaicBlock", 12, 2, 64, SNIP, 44),
    f("snip.annotation.blurRadius", 8.0, 0.0, 64.0, SNIP, 44),
    b("snip.scrollAdjustEnabled", true, SNIP, 45),
    e("snip.scrollMode", SCROLL_MODES, "auto", SNIP, 45),
    i("snip.scrollMaxHeight", 32_768, 32_768, 400_000, SNIP, 45),
    fratio("snip.pinDefaultAlpha", 1.0, 0.0, 1.0, SNIP, 46),
    i("snip.pinRecoverableCount", 1, 1, 10, SNIP, 47),
    b("snip.pinDisplayImageFiles", true, SNIP, 48),
    b("snip.ocrPinResult", false, SNIP, 49),
    b("snip.toolbar.showHints", true, SNIP, 50),
    e("snip.toolbar.position", TOOLBAR_POSITIONS, "top", SNIP, 50),
    b("snip.toolbar.pinned", false, SNIP, 50),
    l("snip.toolbar.actions", EMPTY, SNIP, 50),
    l("snip.toolbar.order", EMPTY, SNIP, 50),
    l("snip.toolbar.hidden", EMPTY, SNIP, 50),
    // 78 输出增强 / 命名模板 / 历史（M11.5）
    t("snip.namingTemplate", DEFAULT_NAMING_TEMPLATE, SNIP, 78),
    e("snip.outputPreset", OUTPUT_PRESETS, "none", SNIP, 78),
    t("snip.outputBackground", DEFAULT_OUTPUT_BACKGROUND, SNIP, 78),
    i("snip.historyLimit", 20, 1, 20, SNIP, 78),
    // 51 截图完成事件行
    b("notify.snipCaptured.enabled", false, NOTE, 51),
    e("notify.snipCaptured.sound", SOUNDS, "builtin", NOTE, 51),
    e(
        "notify.snipCaptured.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        51,
    ),
    e("notify.snipCaptured.haptic", HAPTICS, "standard", NOTE, 51),
    // 53–57 互传
    t(
        "transfer.receiveDirectoryPath",
        "~/Downloads/局域网互传",
        XFER,
        53,
    ),
    b("transfer.autoAccept.enabled", false, XFER, 54),
    i("transfer.autoAccept.minutes", 10, 5, 30, XFER, 55),
    rt(i(
        "transfer.autoAccept.windowStart",
        0,
        0,
        i64::MAX,
        XFER,
        56,
    )),
    i(
        "transfer.autoAccept.sizeThresholdMB",
        0,
        0,
        i64::MAX,
        XFER,
        57,
    ),
    // 58 传输完成事件行
    b("notify.transferFinished.enabled", true, NOTE, 58),
    e("notify.transferFinished.sound", SOUNDS, "builtin", NOTE, 58),
    e(
        "notify.transferFinished.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        58,
    ),
    e("notify.transferFinished.haptic", HAPTICS, "off", NOTE, 58),
    // 60 通知全局音量
    fratio("notify.inAppVolume", 1.0, 0.0, 1.0, NOTE, 60),
    // 64–68 Token
    // M15 修正：默认取既有行为（自动索引开 / 60s / 四类来源都开），键名未变。
    b("token.autoIndex.enabled", true, TOK, 64),
    ims(
        "token.autoIndex.interval",
        60_000,
        60_000,
        3_600_000,
        TOK,
        65,
    ),
    e("token.selectedSource", TOKEN_SOURCES, "all", TOK, 66),
    b("token.source.<id>.enabled", true, TOK, 67),
    t("token.source.<id>.rootPath", "", TOK, 68),
    t("harness.sessionsRootPath", "", TOK, 68),
    // 70–73 系统
    b("systemMonitor.panel.thermal", true, SYS, 70),
    b("systemMonitor.panel.cpu", true, SYS, 71),
    b("systemMonitor.panel.gpu", true, SYS, 71),
    b("systemMonitor.panel.memory", true, SYS, 71),
    b("systemMonitor.panel.disk", true, SYS, 71),
    b("systemMonitor.menuBar.showsCPU", false, SYS, 72),
    ims("systemMonitor.sampleInterval", 1_000, 500, 5_000, SYS, 73),
    // 80 历史保留期（M16.3）：7/14/30 天档位，默认 7，读时 clamp 7–30。
    i("systemMonitor.historyRetentionDays", 7, 7, 30, SYS, 80),
    // 81 传感器历史（M16.4）：默认开启，10s 节流采样白名单温度 / 风扇，保留 24h。
    b("systemMonitor.sensorHistoryEnabled", true, SYS, 84),
    // 84 进程网络历史（M16.4）：开关默认开；采样间隔默认 5s，读时 clamp 3–60 秒。
    b("systemMonitor.processNet.enabled", true, SYS, 84),
    i("systemMonitor.processNet.intervalSecs", 5, 3, 60, SYS, 84),
    // 75–76 关于
    file("version.env", "version.env", ABOUT, 75),
    b("update.autoInstall", false, ABOUT, 76),
    rt(i("update.lastCheckAt", 0, 0, i64::MAX, ABOUT, 76)),
    // 77 系统告警（M13.5）：事件四列 + 四条规则的阈值 / 持续时长 + 全局冷却期
    b("notify.systemAlert.enabled", false, NOTE, 77),
    e("notify.systemAlert.sound", SOUNDS, "builtin", NOTE, 77),
    e(
        "notify.systemAlert.presentation",
        PRESENTATIONS,
        "bannerSound",
        NOTE,
        77,
    ),
    e("notify.systemAlert.haptic", HAPTICS, "off", NOTE, 77),
    fpct(
        "notify.systemAlertRules.cpu.threshold",
        90.0,
        10.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.cpu.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.cpu.enabled", true, NOTE, 77),
    f(
        "notify.systemAlertRules.cpu.recover",
        0.0,
        0.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.cpu.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    fpct(
        "notify.systemAlertRules.memory.threshold",
        90.0,
        10.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.memory.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.memory.enabled", true, NOTE, 77),
    f(
        "notify.systemAlertRules.memory.recover",
        0.0,
        0.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.memory.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    fpct(
        "notify.systemAlertRules.diskFree.threshold",
        10.0,
        1.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.diskFree.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.diskFree.enabled", true, NOTE, 77),
    f(
        "notify.systemAlertRules.diskFree.recover",
        0.0,
        0.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.diskFree.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    f(
        "notify.systemAlertRules.thermal.threshold",
        95.0,
        30.0,
        120.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.thermal.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.thermal.enabled", true, NOTE, 77),
    f(
        "notify.systemAlertRules.thermal.recover",
        0.0,
        0.0,
        90.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.thermal.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    fpct(
        "notify.systemAlertRules.swap.threshold",
        80.0,
        10.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.swap.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.swap.enabled", false, NOTE, 77),
    f(
        "notify.systemAlertRules.swap.recover",
        5.0,
        0.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.swap.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    fpct(
        "notify.systemAlertRules.battery.threshold",
        20.0,
        0.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.battery.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.battery.enabled", false, NOTE, 77),
    f(
        "notify.systemAlertRules.battery.recover",
        5.0,
        0.0,
        100.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.battery.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    f(
        "notify.systemAlertRules.gpuTemp.threshold",
        95.0,
        30.0,
        120.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.gpuTemp.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.gpuTemp.enabled", false, NOTE, 77),
    f(
        "notify.systemAlertRules.gpuTemp.recover",
        5.0,
        0.0,
        90.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.gpuTemp.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    f(
        "notify.systemAlertRules.fanRpm.threshold",
        100.0,
        0.0,
        10000.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.fanRpm.sustain",
        10_000,
        0,
        600_000,
        NOTE,
        77,
    ),
    b("notify.systemAlertRules.fanRpm.enabled", false, NOTE, 77),
    f(
        "notify.systemAlertRules.fanRpm.recover",
        100.0,
        0.0,
        10000.0,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.fanRpm.cooldown",
        0,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    ims(
        "notify.systemAlertRules.cooldown",
        300_000,
        0,
        86_400_000,
        NOTE,
        77,
    ),
    // 81 提交后动作 / 快速动作条（M16.4）
    e(
        "snip.afterCapture.action",
        AFTER_CAPTURE_ACTIONS,
        "saveAndCopy",
        SNIP,
        81,
    ),
    t("snip.afterCapture.openWith", "", SNIP, 81),
    b("snip.afterCapture.showQuickActions", false, SNIP, 81),
];
