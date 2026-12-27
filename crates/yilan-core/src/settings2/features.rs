//! 剪贴板、截图与贴图、局域网互传（契约 §2 第 26–58 行）。

use serde::{Deserialize, Serialize};

use super::{clamp_f64, clamp_i64, dedupe_trim, non_negative_or, one_of, positive_or, Normalize};

/// 采集模式白名单（与 `clipboard::CaptureMode` 字面量一致）。
pub const CAPTURE_MODES: [&str; 2] = ["polling", "on_demand"];
pub const PANEL_POSITIONS: [&str; 4] =
    ["cursorScreen", "mainScreen", "activeWindow", "lastPosition"];
/// 置顶项位置白名单（M16.4 · G13）：top 旧行为 / bottom 置顶项排最后。
pub const PIN_TO: [&str; 2] = ["top", "bottom"];
/// 面板最后位置默认值（归一化比例：屏中心）。
pub const PANEL_LAST_POSITION_DEFAULT: &str = "0.5,0.5";
pub const PANEL_HEIGHT_LAYOUTS: [&str; 3] = ["standard", "compact", "tall"];
/// 剪贴板排序模式白名单（M16.2 · G3）。
pub const SORT_MODES: [&str; 3] = ["lastCopiedAt", "firstCopiedAt", "numberOfCopies"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkey {
    pub modifiers: Vec<String>,
    pub key: String,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            modifiers: vec!["alt".into(), "meta".into()],
            key: "v".into(),
        }
    }
}

impl Normalize for Hotkey {
    fn normalize(&mut self) {
        dedupe_trim(&mut self.modifiers);
        self.modifiers.retain(|item| {
            matches!(
                item.as_str(),
                "alt" | "meta" | "ctrl" | "shift" | "fn" | "cmd" | "control" | "option"
            )
        });
        self.key = self.key.trim().to_string();
        if self.key.is_empty() {
            self.key = "v".into();
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipboardSettings {
    pub hotkey: Hotkey,
    pub panel_position: String,
    pub panel_height: i64,
    pub panel_height_layout: String,
    pub quick_paste_enabled: bool,
    pub paused: bool,
    /// 运行态：定时暂停截止时刻（秒）；不参与迁移（契约 §4.3）。
    pub paused_until: f64,
    pub capture_mode: String,
    #[serde(rename = "imageOCREnabled")]
    pub image_ocr_enabled: bool,
    pub max_items: i64,
    pub retention_days: i64,
    pub max_bytes: i64,
    #[serde(rename = "ignoredBundleIDs")]
    pub ignored_bundle_ids: Vec<String>,
    /// M16.2：排序模式（lastCopiedAt / firstCopiedAt / numberOfCopies）。
    pub sort_mode: String,
    /// M16.4 · G13：置顶项位置（top / bottom，默认 top）。
    pub pin_to: String,
    /// M16.2：忽略内容正则（不区分大小写由模式内 (?i) 决定）。
    pub ignored_patterns: Vec<String>,
    /// M16.2：按住修饰键连按主键循环、松开粘贴。
    pub quick_mode_enabled: bool,
    /// M16.2：卡片预览显示换行 / 制表 / 首尾空格符号。
    pub show_special_symbols: bool,
    /// M16.4 · G6：链接视觉预览（默认 true）。
    pub link_preview_enabled: bool,
    /// M16.4 · G9 阶段 A：口令锁屏开关（默认 false）。
    pub lock_enabled: bool,
    /// M16.4 · G9 阶段 A：空闲自动锁定秒数（默认 300，clamp 30..=3600）。
    pub lock_timeout_secs: i64,
    /// M24 · D7：粘贴后保持弹窗打开（默认 false，保持原粘贴后收起行为）。
    pub paste_keep_open: bool,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            panel_position: "cursorScreen".into(),
            panel_height: 620,
            panel_height_layout: "standard".into(),
            quick_paste_enabled: true,
            paused: false,
            paused_until: 0.0,
            capture_mode: "polling".into(),
            image_ocr_enabled: true,
            max_items: 500,
            retention_days: 30,
            max_bytes: 100 * 1024 * 1024,
            ignored_bundle_ids: Vec::new(),
            sort_mode: "lastCopiedAt".into(),
            pin_to: "top".into(),
            ignored_patterns: Vec::new(),
            quick_mode_enabled: true,
            show_special_symbols: true,
            link_preview_enabled: true,
            lock_enabled: false,
            lock_timeout_secs: crate::clipboard::lock::LOCK_TIMEOUT_DEFAULT_SECS,
            paste_keep_open: false,
        }
    }
}

impl Normalize for ClipboardSettings {
    fn normalize(&mut self) {
        self.hotkey.normalize();
        one_of(&mut self.panel_position, &PANEL_POSITIONS, "cursorScreen");
        self.panel_height = clamp_i64(self.panel_height, 200, 2_000);
        one_of(
            &mut self.panel_height_layout,
            &PANEL_HEIGHT_LAYOUTS,
            "standard",
        );
        one_of(&mut self.capture_mode, &CAPTURE_MODES, "polling");
        self.max_items = positive_or(self.max_items, 500).min(10_000);
        self.retention_days = positive_or(self.retention_days, 30).min(3_650);
        self.max_bytes = non_negative_or(self.max_bytes, 100 * 1024 * 1024);
        self.paused_until = clamp_f64(self.paused_until, 0.0, f64::MAX, 0.0);
        dedupe_trim(&mut self.ignored_bundle_ids);
        for id in &mut self.ignored_bundle_ids {
            *id = id.to_ascii_lowercase();
        }
        dedupe_trim(&mut self.ignored_bundle_ids);
        one_of(&mut self.sort_mode, &SORT_MODES, "lastCopiedAt");
        one_of(&mut self.pin_to, &PIN_TO, "top");
        dedupe_trim(&mut self.ignored_patterns);
        self.lock_timeout_secs = crate::clipboard::lock::clamp_timeout(self.lock_timeout_secs);
    }
}

/// 面板高度档相对基准 `panelHeight` 的偏移（pt）：standard = 基准，compact −100，tall +100。
/// 生效高度 = clamp(panelHeight + 偏移, PANEL_HEIGHT_MIN, PANEL_HEIGHT_MAX)。
pub const PANEL_HEIGHT_MIN: i64 = 420;
pub const PANEL_HEIGHT_MAX: i64 = 900;
pub const PANEL_HEIGHT_COMPACT_DELTA: i64 = -100;
pub const PANEL_HEIGHT_TALL_DELTA: i64 = 100;

/// 档位偏移；未知档按 standard（0）。
pub fn panel_layout_delta(layout: &str) -> i64 {
    match layout {
        "compact" => PANEL_HEIGHT_COMPACT_DELTA,
        "tall" => PANEL_HEIGHT_TALL_DELTA,
        _ => 0,
    }
}

/// 剪贴板页实际生效的面板高度（pt）：基准 `panelHeight` 加档位偏移后夹到 420–900。
/// 默认 `panelHeight=620` / `standard` → 620；`compact` → 520；`tall` → 720。
pub fn effective_panel_height(settings: &ClipboardSettings) -> i64 {
    let layout = if PANEL_HEIGHT_LAYOUTS.contains(&settings.panel_height_layout.as_str()) {
        settings.panel_height_layout.as_str()
    } else {
        "standard"
    };
    (settings.panel_height + panel_layout_delta(layout)).clamp(PANEL_HEIGHT_MIN, PANEL_HEIGHT_MAX)
}

/// 一块屏幕的矩形（物理像素、左上原点、多屏可为负）。
/// core 不依赖平台类型，桌面侧把 `tauri::Monitor` 折成它再调用下面的纯函数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelMonitor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl PanelMonitor {
    /// 点是否落在屏内（左闭右开，避免相邻两屏边界重复命中）。
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// 点落在哪块屏：按列表顺序返回第一块包含该点的屏；落在屏缝/越界返回 None。
pub fn monitor_index_at(monitors: &[PanelMonitor], x: f64, y: f64) -> Option<usize> {
    monitors.iter().position(|monitor| monitor.contains(x, y))
}

/// 面板位置档 → 屏幕索引。
/// cursorScreen：鼠标所在屏（现状默认）；mainScreen：主屏；activeWindow：前台窗口所在屏。
/// 目标缺失时逐级回落：cursor → main → fallback（托盘所在屏）→ 0；没有屏幕返回 None。
pub fn pick_panel_monitor(
    position: &str,
    cursor: Option<usize>,
    main: Option<usize>,
    active: Option<usize>,
    fallback: Option<usize>,
    count: usize,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let valid = |index: Option<usize>| index.filter(|index| *index < count);
    let (primary, secondary) = match position {
        "mainScreen" => (valid(main), valid(cursor)),
        "activeWindow" => (valid(active), valid(cursor)),
        _ => (valid(cursor), valid(main)),
    };
    primary
        .or(secondary)
        .or(valid(main))
        .or(valid(fallback))
        .or(Some(0))
}

/// 把面板左上角（物理像素）夹进目标屏：整块面板留在屏内；面板比屏大时贴屏左上。
/// 非有限输入按屏原点处理（不 panic）。
pub fn clamp_panel_origin(
    x: f64,
    y: f64,
    panel_w: f64,
    panel_h: f64,
    screen: PanelMonitor,
) -> (f64, f64) {
    let min_x = screen.x;
    let max_x = (screen.x + screen.width - panel_w).max(screen.x);
    let min_y = screen.y;
    let max_y = (screen.y + screen.height - panel_h).max(screen.y);
    let x = if x.is_finite() {
        x.clamp(min_x, max_x)
    } else {
        min_x
    };
    let y = if y.is_finite() {
        y.clamp(min_y, max_y)
    } else {
        min_y
    };
    (x, y)
}

/// 面板最后位置（M16.4 · G13）：归一化 "x,y" = 面板中心相对所在屏的比例（0..=1）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelSettings {
    pub last_position: String,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            last_position: PANEL_LAST_POSITION_DEFAULT.into(),
        }
    }
}

impl Normalize for PanelSettings {
    fn normalize(&mut self) {
        self.last_position = canonical_panel_position(&self.last_position);
    }
}

/// 解析 "x,y"：两端 trim 后为有限数且都在 0..=1 才合法；否则 None（调用方回默认）。
pub fn parse_panel_position(raw: &str) -> Option<(f64, f64)> {
    let (x, y) = raw.trim().split_once(',')?;
    let x: f64 = x.trim().parse().ok()?;
    let y: f64 = y.trim().parse().ok()?;
    let valid = |value: f64| value.is_finite() && (0.0..=1.0).contains(&value);
    (valid(x) && valid(y)).then_some((x, y))
}

/// 规范文本：每端 clamp 到 0..=1、四舍五入到 4 位小数并去尾零（0.50 → 0.5，-0 → 0）。
pub fn format_panel_position(x: f64, y: f64) -> String {
    let clean = |value: f64| {
        let rounded = (value.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
        let rounded = if rounded == 0.0 { 0.0 } else { rounded };
        format!("{rounded}")
    };
    format!("{},{}", clean(x), clean(y))
}

/// 归一化 panel.lastPosition：合法 → 规范形式；非法 / 损坏 → 默认 "0.5,0.5"。
pub fn canonical_panel_position(raw: &str) -> String {
    match parse_panel_position(raw) {
        Some((x, y)) => format_panel_position(x, y),
        None => PANEL_LAST_POSITION_DEFAULT.to_string(),
    }
}

/// 拖动结束：面板矩形（物理像素）→ 面板中心相对所在屏的比例（0..=1）。
/// 屏幕尺寸非法 / 非有限输入 → (0.5, 0.5)。
pub fn normalize_panel_position(
    x: f64,
    y: f64,
    panel_w: f64,
    panel_h: f64,
    screen: PanelMonitor,
) -> (f64, f64) {
    if !screen.width.is_finite()
        || !screen.height.is_finite()
        || screen.width <= 0.0
        || screen.height <= 0.0
    {
        return (0.5, 0.5);
    }
    let ratio = |origin: f64, size: f64, screen_origin: f64, screen_size: f64| {
        let value = (origin + size / 2.0 - screen_origin) / screen_size;
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    (
        ratio(x, panel_w, screen.x, screen.width),
        ratio(y, panel_h, screen.y, screen.height),
    )
}

/// 还原：归一化比例 → 面板左上角（物理像素），整块夹进屏内（与 clamp_panel_origin 同口径）。
pub fn panel_origin_from_ratio(
    nx: f64,
    ny: f64,
    panel_w: f64,
    panel_h: f64,
    screen: PanelMonitor,
) -> (f64, f64) {
    let valid = |value: f64| {
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let x = screen.x + valid(nx) * screen.width - panel_w / 2.0;
    let y = screen.y + valid(ny) * screen.height - panel_h / 2.0;
    clamp_panel_origin(x, y, panel_w, panel_h, screen)
}

/// lastPosition 档选屏：面板上次所在屏（仍存在）→ 鼠标屏 → 主屏 → 托盘所在屏 → 0。
pub fn pick_last_position_monitor(
    current: Option<usize>,
    cursor: Option<usize>,
    main: Option<usize>,
    fallback: Option<usize>,
    count: usize,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let valid = |index: Option<usize>| index.filter(|index| *index < count);
    valid(current)
        .or(valid(cursor))
        .or(valid(main))
        .or(valid(fallback))
        .or(Some(0))
}
pub const SAVE_FORMATS: [&str; 2] = ["png", "jpeg"];
/// M16.4：默认确认提交后的动作白名单（与 `snip::after_capture::AFTER_CAPTURE_ACTIONS` 一致）。
pub const AFTER_CAPTURE_ACTIONS: [&str; 3] = ["saveAndCopy", "copyOnly", "saveOnly"];
pub const TOOLBAR_POSITIONS: [&str; 4] = ["top", "bottom", "left", "right"];
/// 输出增强预设（M11.5）：与 core `snip::beautify::OutputPreset` 白名单一致。
pub const OUTPUT_PRESETS: [&str; 5] = ["none", "padding", "rounded", "shadow", "card"];
/// 命名模板默认值（M11.5）：展开后即旧 `Snipaste_yyyy-MM-dd_HH-mm-ss`。
pub const DEFAULT_NAMING_TEMPLATE: &str = "Snipaste_{date}_{time}";
/// 输出预设默认背景色。
pub const DEFAULT_OUTPUT_BACKGROUND: &str = "#F2F2F7";
/// 历史保留条数上限。
pub const HISTORY_LIMIT_MAX: i64 = 20;

fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SnipHotkeys {
    pub region: String,
    pub window: String,
    pub full_screen: String,
    pub scroll: String,
    pub ocr: String,
    pub pin: String,
}

fn chord(key: &str) -> String {
    format!("ctrl+shift+{key}")
}

impl Default for SnipHotkeys {
    fn default() -> Self {
        Self {
            region: chord("s"),
            window: chord("w"),
            full_screen: chord("f"),
            scroll: chord("l"),
            ocr: chord("o"),
            pin: chord("p"),
        }
    }
}

impl Normalize for SnipHotkeys {
    fn normalize(&mut self) {
        for value in [
            &mut self.region,
            &mut self.window,
            &mut self.full_screen,
            &mut self.scroll,
            &mut self.ocr,
            &mut self.pin,
        ] {
            *value = value.trim().to_string();
        }
        if self.region.is_empty() {
            self.region = chord("s");
        }
        if self.window.is_empty() {
            self.window = chord("w");
        }
        if self.full_screen.is_empty() {
            self.full_screen = chord("f");
        }
        if self.scroll.is_empty() {
            self.scroll = chord("l");
        }
        if self.ocr.is_empty() {
            self.ocr = chord("o");
        }
        if self.pin.is_empty() {
            self.pin = chord("p");
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AnnotationSettings {
    pub color: String,
    pub line_width: f64,
    pub dashed: bool,
    pub font_size: f64,
    pub bold: bool,
    pub font_family: String,
    pub mosaic_block: i64,
    pub blur_radius: f64,
}

impl Default for AnnotationSettings {
    fn default() -> Self {
        Self {
            color: "#FF3B30".into(),
            line_width: 3.0,
            dashed: false,
            font_size: 14.0,
            bold: false,
            font_family: "system".into(),
            mosaic_block: 12,
            blur_radius: 8.0,
        }
    }
}

impl Normalize for AnnotationSettings {
    fn normalize(&mut self) {
        self.color = self.color.trim().to_string();
        if !is_hex_color(&self.color) {
            self.color = "#FF3B30".into();
        }
        self.line_width = clamp_f64(self.line_width, 1.0, 20.0, 3.0);
        self.font_size = clamp_f64(self.font_size, 8.0, 96.0, 14.0);
        self.font_family = self.font_family.trim().to_string();
        if self.font_family.is_empty() {
            self.font_family = "system".into();
        }
        self.mosaic_block = clamp_i64(self.mosaic_block, 2, 64);
        self.blur_radius = clamp_f64(self.blur_radius, 0.0, 64.0, 8.0);
    }
}

/// `#RRGGBB` 或 `#RRGGBBAA`；不合法回默认色。
pub fn is_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolbarSettings {
    pub show_hints: bool,
    pub position: String,
    pub pinned: bool,
    pub actions: Vec<String>,
    pub order: Vec<String>,
    pub hidden: Vec<String>,
}

impl Default for ToolbarSettings {
    fn default() -> Self {
        Self {
            show_hints: true,
            position: "bottom".into(),
            pinned: false,
            actions: Vec::new(),
            order: Vec::new(),
            hidden: Vec::new(),
        }
    }
}

impl Normalize for ToolbarSettings {
    fn normalize(&mut self) {
        one_of(&mut self.position, &TOOLBAR_POSITIONS, "bottom");
        dedupe_trim(&mut self.actions);
        dedupe_trim(&mut self.order);
        dedupe_trim(&mut self.hidden);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SnipSettings {
    pub hotkey: SnipHotkeys,
    pub auto_save_after_copy: bool,
    pub save_format: String,
    pub jpeg_quality: f64,
    pub quick_save_directory_path: String,
    pub annotation: AnnotationSettings,
    pub scroll_adjust_enabled: bool,
    /// 长截图模式（M16.4）：auto / manual / up。
    pub scroll_mode: String,
    /// 长截图最大高度（M16.4，像素）：32768..=400000，默认 32768。
    pub scroll_max_height: i64,
    pub pin_default_alpha: f64,
    pub pin_recoverable_count: i64,
    pub pin_display_image_files: bool,
    pub ocr_pin_result: bool,
    pub toolbar: ToolbarSettings,
    /// M16.4：提交后动作 / 快速动作条配置（`snip.afterCapture.*`）。
    pub after_capture: AfterCaptureSettings,
    /// 命名模板（M11.5）：`{date}` `{time}` `{datetime}` `{timestamp}` `{seq}` 等占位符。
    pub naming_template: String,
    /// 输出增强预设（M11.5）：none / padding / rounded / shadow / card。
    pub output_preset: String,
    /// 输出增强背景色（#RRGGBB）。
    pub output_background: String,
    /// 最近截图历史条数（1–20）。
    pub history_limit: i64,
}

impl Default for SnipSettings {
    fn default() -> Self {
        Self {
            hotkey: SnipHotkeys::default(),
            auto_save_after_copy: false,
            save_format: "png".into(),
            jpeg_quality: 0.9,
            quick_save_directory_path: "~/Pictures/Yilan".into(),
            annotation: AnnotationSettings::default(),
            scroll_adjust_enabled: true,
            scroll_mode: "auto".into(),
            scroll_max_height: 32_768,
            pin_default_alpha: 1.0,
            pin_recoverable_count: 1,
            pin_display_image_files: true,
            ocr_pin_result: false,
            toolbar: ToolbarSettings::default(),
            after_capture: AfterCaptureSettings::default(),
            naming_template: DEFAULT_NAMING_TEMPLATE.to_string(),
            output_preset: "none".to_string(),
            output_background: DEFAULT_OUTPUT_BACKGROUND.to_string(),
            history_limit: HISTORY_LIMIT_MAX,
        }
    }
}

impl Normalize for SnipSettings {
    fn normalize(&mut self) {
        self.hotkey.normalize();
        one_of(&mut self.save_format, &SAVE_FORMATS, "png");
        self.jpeg_quality = clamp_f64(self.jpeg_quality, 0.3, 1.0, 0.9);
        self.quick_save_directory_path = self.quick_save_directory_path.trim().to_string();
        self.annotation.normalize();
        one_of(&mut self.scroll_mode, &["auto", "manual", "up"], "auto");
        self.scroll_max_height = clamp_i64(self.scroll_max_height, 32_768, 400_000);
        self.pin_default_alpha = clamp_f64(self.pin_default_alpha, 0.0, 1.0, 1.0);
        self.pin_recoverable_count = clamp_i64(self.pin_recoverable_count, 1, 10);
        self.toolbar.normalize();
        self.after_capture.normalize();
        self.naming_template = self.naming_template.trim().to_string();
        if self.naming_template.is_empty() {
            self.naming_template = DEFAULT_NAMING_TEMPLATE.to_string();
        }
        self.naming_template = truncate_chars(&self.naming_template, 120);
        one_of(&mut self.output_preset, &OUTPUT_PRESETS, "none");
        self.output_background = self.output_background.trim().to_string();
        if !is_hex_color(&self.output_background) || self.output_background.len() != 7 {
            self.output_background = DEFAULT_OUTPUT_BACKGROUND.to_string();
        }
        if self.history_limit <= 0 {
            self.history_limit = HISTORY_LIMIT_MAX;
        }
        self.history_limit = self.history_limit.clamp(1, HISTORY_LIMIT_MAX);
    }
}

/// `snip.afterCapture.*`（M16.4）：默认确认动作、用配置 App 打开、提交后是否停留显示快速动作条。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AfterCaptureSettings {
    /// `saveAndCopy`（默认）/ `copyOnly` / `saveOnly`；决定 Enter /「完成」/ ⌘F 的行为。
    pub action: String,
    /// 配置的 App（bundle id 或名称）；空 = 未配置。校验在 `validate_open_with`（命令层）。
    pub open_with: String,
    /// 提交后覆盖层是否停留显示快速动作条（M23 默认 true；用户显式 false 保留）。
    pub show_quick_actions: bool,
}

impl Default for AfterCaptureSettings {
    fn default() -> Self {
        Self {
            action: "saveAndCopy".into(),
            open_with: String::new(),
            show_quick_actions: true,
        }
    }
}

impl Normalize for AfterCaptureSettings {
    fn normalize(&mut self) {
        one_of(&mut self.action, &AFTER_CAPTURE_ACTIONS, "saveAndCopy");
        self.open_with = truncate_chars(self.open_with.trim(), 128);
    }
}

/// 免配对窗口时长档：只用 5 / 10 / 30 分钟。
pub const AUTO_ACCEPT_MINUTES: [i64; 3] = [5, 10, 30];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoAcceptSettings {
    pub enabled: bool,
    pub minutes: i64,
    /// 运行态：本轮免配对窗口开始时刻（毫秒）；不参与迁移。
    pub window_start: i64,
    /// 0 = 不限制体积。
    #[serde(rename = "sizeThresholdMB")]
    pub size_threshold_mb: i64,
}

impl Default for AutoAcceptSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            minutes: 10,
            window_start: 0,
            size_threshold_mb: 0,
        }
    }
}

impl Normalize for AutoAcceptSettings {
    fn normalize(&mut self) {
        if !AUTO_ACCEPT_MINUTES.contains(&self.minutes) {
            self.minutes = 10;
        }
        self.window_start = non_negative_or(self.window_start, 0);
        self.size_threshold_mb = non_negative_or(self.size_threshold_mb, 0);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TransferSettings {
    pub receive_directory_path: String,
    pub auto_accept: AutoAcceptSettings,
}

impl Default for TransferSettings {
    fn default() -> Self {
        Self {
            receive_directory_path: "~/Downloads/局域网互传".into(),
            auto_accept: AutoAcceptSettings::default(),
        }
    }
}

impl Normalize for TransferSettings {
    fn normalize(&mut self) {
        self.receive_directory_path = self.receive_directory_path.trim().to_string();
        if self.receive_directory_path.is_empty() {
            self.receive_directory_path = "~/Downloads/局域网互传".into();
        }
        self.auto_accept.normalize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_defaults_match_contract_rows() {
        let clipboard = ClipboardSettings::default();
        assert_eq!(clipboard.max_items, 500);
        assert_eq!(clipboard.retention_days, 30);
        assert_eq!(clipboard.max_bytes, 100 * 1024 * 1024);
        assert!(clipboard.quick_paste_enabled);
        assert!(!clipboard.paused);
        assert_eq!(clipboard.capture_mode, "polling");
        assert!(clipboard.link_preview_enabled);
        assert!(!clipboard.lock_enabled);
        assert_eq!(clipboard.lock_timeout_secs, 300);
    }

    #[test]
    fn clipboard_lock_timeout_is_clamped() {
        let mut low = ClipboardSettings {
            lock_timeout_secs: 5,
            ..ClipboardSettings::default()
        };
        low.normalize();
        assert_eq!(low.lock_timeout_secs, 30);
        let mut high = ClipboardSettings {
            lock_timeout_secs: 9999,
            ..ClipboardSettings::default()
        };
        high.normalize();
        assert_eq!(high.lock_timeout_secs, 3600);
    }

    #[test]
    fn clipboard_numbers_are_clamped_or_defaulted() {
        let mut clipboard = ClipboardSettings {
            max_items: 0,
            retention_days: -2,
            max_bytes: -1,
            panel_height: 10,
            ..ClipboardSettings::default()
        };
        clipboard.normalize();
        assert_eq!(clipboard.max_items, 500);
        assert_eq!(clipboard.retention_days, 30);
        assert_eq!(clipboard.max_bytes, 100 * 1024 * 1024);
        assert_eq!(clipboard.panel_height, 200);
    }

    #[test]
    fn clipboard_invalid_enums_fall_back() {
        let mut clipboard = ClipboardSettings {
            capture_mode: "push".into(),
            panel_position: "elsewhere".into(),
            panel_height_layout: "huge".into(),
            ..ClipboardSettings::default()
        };
        clipboard.normalize();
        assert_eq!(clipboard.capture_mode, "polling");
        assert_eq!(clipboard.panel_position, "cursorScreen");
        assert_eq!(clipboard.panel_height_layout, "standard");
    }

    #[test]
    fn clipboard_ignored_bundles_are_lowercased_and_deduped() {
        let mut clipboard = ClipboardSettings {
            ignored_bundle_ids: vec![
                " Com.Apple.Safari ".into(),
                "com.apple.safari".into(),
                "".into(),
            ],
            ..ClipboardSettings::default()
        };
        clipboard.normalize();
        assert_eq!(clipboard.ignored_bundle_ids, vec!["com.apple.safari"]);
    }

    #[test]
    fn hotkey_blank_key_falls_back_to_v() {
        let mut hotkey = Hotkey {
            modifiers: vec![" ".into(), "meta".into(), "meta".into()],
            key: "  ".into(),
        };
        hotkey.normalize();
        assert_eq!(hotkey.key, "v");
        assert_eq!(hotkey.modifiers, vec!["meta"]);
    }

    #[test]
    fn snip_jpeg_quality_and_alpha_are_clamped() {
        let mut snip = SnipSettings {
            jpeg_quality: 9.9,
            pin_default_alpha: -1.0,
            pin_recoverable_count: 42,
            save_format: "webp".into(),
            ..SnipSettings::default()
        };
        snip.normalize();
        assert_eq!(snip.jpeg_quality, 1.0);
        assert_eq!(snip.pin_default_alpha, 0.0);
        assert_eq!(snip.pin_recoverable_count, 10);
        assert_eq!(snip.save_format, "png");
    }

    #[test]
    fn snip_after_capture_defaults_and_normalize() {
        let snip = SnipSettings::default();
        assert_eq!(snip.after_capture.action, "saveAndCopy");
        assert_eq!(snip.after_capture.open_with, "");
        assert!(snip.after_capture.show_quick_actions);

        let mut bad = SnipSettings {
            after_capture: AfterCaptureSettings {
                action: "fancy".into(),
                open_with: "  Preview  ".into(),
                show_quick_actions: true,
            },
            ..SnipSettings::default()
        };
        bad.normalize();
        assert_eq!(bad.after_capture.action, "saveAndCopy");
        assert_eq!(bad.after_capture.open_with, "Preview");
        assert!(bad.after_capture.show_quick_actions);

        for action in ["saveAndCopy", "copyOnly", "saveOnly"] {
            let mut custom = SnipSettings {
                after_capture: AfterCaptureSettings {
                    action: action.into(),
                    open_with: "x".repeat(200),
                    show_quick_actions: false,
                },
                ..SnipSettings::default()
            };
            custom.normalize();
            assert_eq!(custom.after_capture.action, action);
            assert_eq!(custom.after_capture.open_with.chars().count(), 128);
        }

        // 旧 settings JSON 缺 afterCapture → 默认值
        let parsed: SnipSettings =
            serde_json::from_value(serde_json::json!({ "saveFormat": "jpeg" }))
                .unwrap_or_else(|_| SnipSettings::default());
        assert_eq!(parsed.after_capture.action, "saveAndCopy");
        assert_eq!(parsed.after_capture.open_with, "");
        // M23：缺省按 true（快速动作条默认出现）。
        assert!(parsed.after_capture.show_quick_actions);

        // M23：用户显式 false 保留。
        let explicit: SnipSettings = serde_json::from_value(serde_json::json!({
            "afterCapture": { "showQuickActions": false }
        }))
        .unwrap();
        assert!(!explicit.after_capture.show_quick_actions);
    }

    #[test]
    fn snip_empty_path_and_bad_color_fall_back() {
        let mut snip = SnipSettings::default();
        snip.annotation.color = "red".into();
        snip.annotation.normalize();
        assert_eq!(snip.annotation.color, "#FF3B30");
        assert!(is_hex_color("#A1b2C3"));
        assert!(!is_hex_color("#12345"));
    }

    #[test]
    fn transfer_minutes_snap_to_allowed_values() {
        let mut transfer = TransferSettings::default();
        transfer.auto_accept.minutes = 7;
        transfer.auto_accept.size_threshold_mb = -5;
        transfer.normalize();
        assert_eq!(transfer.auto_accept.minutes, 10);
        assert_eq!(transfer.auto_accept.size_threshold_mb, 0);
        transfer.auto_accept.minutes = 30;
        transfer.normalize();
        assert_eq!(transfer.auto_accept.minutes, 30);
    }

    #[test]
    fn snip_m115_keys_default_and_normalize() {
        let snip = SnipSettings::default();
        assert_eq!(snip.naming_template, "Snipaste_{date}_{time}");
        assert_eq!(snip.output_preset, "none");
        assert_eq!(snip.output_background, "#F2F2F7");
        assert_eq!(snip.history_limit, 20);

        let mut bad = SnipSettings {
            naming_template: "   ".into(),
            output_preset: "fancy".into(),
            output_background: "red".into(),
            history_limit: 0,
            ..SnipSettings::default()
        };
        bad.normalize();
        assert_eq!(bad.naming_template, "Snipaste_{date}_{time}");
        assert_eq!(bad.output_preset, "none");
        assert_eq!(bad.output_background, "#F2F2F7");
        assert_eq!(bad.history_limit, 20);

        let mut custom = SnipSettings {
            naming_template: "  shot_{date}_{seq}  ".into(),
            output_preset: "CARD".into(),
            output_background: "#000000".into(),
            history_limit: 99,
            ..SnipSettings::default()
        };
        custom.normalize();
        assert_eq!(custom.naming_template, "shot_{date}_{seq}");
        assert_eq!(custom.output_preset, "card");
        assert_eq!(custom.output_background, "#000000");
        assert_eq!(custom.history_limit, 20);
        custom.history_limit = -3;
        custom.normalize();
        assert_eq!(custom.history_limit, 20);
        custom.history_limit = 4;
        custom.normalize();
        assert_eq!(custom.history_limit, 4);
        // 旧 settings JSON 缺新字段 → 默认值，向后兼容
        let old = serde_json::json!({ "snip": { "saveFormat": "jpeg" } });
        let parsed: SnipSettings =
            serde_json::from_value(old["snip"].clone()).unwrap_or_else(|_| SnipSettings::default());
        assert_eq!(parsed.save_format, "jpeg");
        assert_eq!(parsed.naming_template, "Snipaste_{date}_{time}");
        assert_eq!(parsed.output_preset, "none");
        assert_eq!(parsed.history_limit, 20);
        // 超长模板截断到 120 字符
        let mut long = SnipSettings {
            naming_template: "x".repeat(200),
            ..SnipSettings::default()
        };
        long.normalize();
        assert_eq!(long.naming_template.chars().count(), 120);
    }

    #[test]
    fn panel_height_defaults_match_current_behavior() {
        let settings = ClipboardSettings::default();
        assert_eq!(settings.panel_position, "cursorScreen");
        assert_eq!(settings.panel_height, 620);
        assert_eq!(settings.panel_height_layout, "standard");
        assert_eq!(effective_panel_height(&settings), 620);
    }

    #[test]
    fn panel_height_layouts_offset_and_clamp() {
        let mut settings = ClipboardSettings {
            panel_height_layout: "compact".into(),
            ..ClipboardSettings::default()
        };
        assert_eq!(effective_panel_height(&settings), 520);
        settings.panel_height_layout = "tall".into();
        assert_eq!(effective_panel_height(&settings), 720);
        settings.panel_height = 800;
        assert_eq!(effective_panel_height(&settings), 900);
        settings.panel_height_layout = "standard".into();
        assert_eq!(effective_panel_height(&settings), 800);
        settings.panel_height_layout = "compact".into();
        assert_eq!(effective_panel_height(&settings), 700);
        settings.panel_height = 100;
        settings.panel_height_layout = "standard".into();
        assert_eq!(effective_panel_height(&settings), 420);
        settings.panel_height = 2000;
        assert_eq!(effective_panel_height(&settings), 900);
        settings.panel_height_layout = "bogus".into();
        assert_eq!(effective_panel_height(&settings), 900);
    }

    #[test]
    fn panel_position_prefers_selected_screen_and_falls_back() {
        let screens = [
            PanelMonitor {
                x: -1920.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
            PanelMonitor {
                x: 0.0,
                y: 0.0,
                width: 2560.0,
                height: 1440.0,
            },
        ];
        assert_eq!(monitor_index_at(&screens, -10.0, 500.0), Some(0));
        assert_eq!(monitor_index_at(&screens, 0.0, 0.0), Some(1));
        assert_eq!(monitor_index_at(&screens, 5000.0, 500.0), None);
        // cursorScreen：鼠标屏优先
        assert_eq!(
            pick_panel_monitor("cursorScreen", Some(0), Some(1), Some(1), Some(1), 2),
            Some(0)
        );
        // mainScreen：主屏优先
        assert_eq!(
            pick_panel_monitor("mainScreen", Some(0), Some(1), Some(0), Some(0), 2),
            Some(1)
        );
        // activeWindow：前台窗口屏优先
        assert_eq!(
            pick_panel_monitor("activeWindow", Some(0), Some(0), Some(1), Some(0), 2),
            Some(1)
        );
        // 目标缺失逐级回落：active → cursor → main → fallback → 0
        assert_eq!(
            pick_panel_monitor("activeWindow", Some(0), Some(1), None, Some(1), 2),
            Some(0)
        );
        assert_eq!(
            pick_panel_monitor("mainScreen", None, None, None, Some(0), 2),
            Some(0)
        );
        assert_eq!(
            pick_panel_monitor("cursorScreen", None, None, None, None, 2),
            Some(0)
        );
        // 越界索引视为缺失；未知位置档按 cursorScreen
        assert_eq!(
            pick_panel_monitor("mainScreen", Some(0), Some(9), None, Some(0), 2),
            Some(0)
        );
        assert_eq!(
            pick_panel_monitor("elsewhere", Some(1), Some(0), None, None, 2),
            Some(1)
        );
        assert_eq!(
            pick_panel_monitor("cursorScreen", Some(0), Some(0), None, None, 0),
            None
        );
    }

    #[test]
    fn panel_origin_is_clamped_into_physical_screen() {
        let screen = PanelMonitor {
            x: 0.0,
            y: 0.0,
            width: 2560.0,
            height: 1440.0,
        };
        // 正常：托盘下方居中（物理像素）
        assert_eq!(
            clamp_panel_origin(1020.0, 60.0, 1040.0, 1240.0, screen),
            (1020.0, 60.0)
        );
        // 右/下越界：整块面板留在屏内
        assert_eq!(
            clamp_panel_origin(2500.0, 1400.0, 1040.0, 1240.0, screen),
            (1520.0, 200.0)
        );
        // 左/上越界
        assert_eq!(
            clamp_panel_origin(-500.0, -20.0, 1040.0, 1240.0, screen),
            (0.0, 0.0)
        );
        // 面板比屏大：贴屏原点
        assert_eq!(
            clamp_panel_origin(100.0, 100.0, 3000.0, 2000.0, screen),
            (0.0, 0.0)
        );
        // 负坐标副屏（主屏左侧）
        let left = PanelMonitor {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        assert_eq!(
            clamp_panel_origin(-3000.0, 900.0, 1040.0, 1040.0, left),
            (-1920.0, 40.0)
        );
        // 非有限输入不 panic，按屏原点
        assert_eq!(
            clamp_panel_origin(f64::NAN, f64::INFINITY, 1040.0, 1240.0, left),
            (-1920.0, 0.0)
        );
    }

    #[test]
    fn pin_to_defaults_to_top_and_normalizes_unknown_values() {
        let mut clipboard = ClipboardSettings::default();
        assert_eq!(clipboard.pin_to, "top");
        clipboard.pin_to = "bottom".into();
        clipboard.normalize();
        assert_eq!(clipboard.pin_to, "bottom");
        clipboard.pin_to = " BOTTOM ".into();
        clipboard.normalize();
        assert_eq!(clipboard.pin_to, "bottom");
        clipboard.pin_to = "side".into();
        clipboard.normalize();
        assert_eq!(clipboard.pin_to, "top");
    }

    #[test]
    fn panel_last_position_parses_and_falls_back_to_center() {
        assert_eq!(parse_panel_position("0.5,0.5"), Some((0.5, 0.5)));
        assert_eq!(parse_panel_position(" 0.25 , 0.8 "), Some((0.25, 0.8)));
        assert_eq!(parse_panel_position("0,1"), Some((0.0, 1.0)));
        for bad in [
            "", "0.5", "0.5,", ",0.2", "1.2,0.5", "-0.1,0.5", "a,b", "NaN,0.5", "0.5,inf",
        ] {
            assert_eq!(parse_panel_position(bad), None, "应拒绝：{bad}");
        }
        assert_eq!(canonical_panel_position("0.5000, 0.80"), "0.5,0.8");
        assert_eq!(canonical_panel_position("0.123456,0.99999"), "0.1235,1");
        assert_eq!(canonical_panel_position("broken"), "0.5,0.5");
        let mut panel = PanelSettings::default();
        assert_eq!(panel.last_position, "0.5,0.5");
        panel.last_position = "2,0.5".into();
        panel.normalize();
        assert_eq!(panel.last_position, "0.5,0.5");
        let parsed: crate::settings2::SettingsV2 = serde_json::from_value(serde_json::json!({
            "panel": { "lastPosition": "0.2,0.9" }
        }))
        .unwrap();
        assert_eq!(parsed.panel.last_position, "0.2,0.9");
    }

    #[test]
    fn panel_position_normalizes_to_screen_ratio_and_restores_clamped() {
        let screen = PanelMonitor {
            x: 0.0,
            y: 0.0,
            width: 2560.0,
            height: 1440.0,
        };
        // 面板左上 (1020, 100)、尺寸 1040x1240：中心 (1540, 720) → (0.6015625, 0.5)
        let (nx, ny) = normalize_panel_position(1020.0, 100.0, 1040.0, 1240.0, screen);
        assert!((nx - 1540.0 / 2560.0).abs() < 1e-9);
        assert!((ny - 0.5).abs() < 1e-9);
        // 往返：比例 → 左上角；再归一化回到同一比例
        let (x, y) = panel_origin_from_ratio(nx, ny, 1040.0, 1240.0, screen);
        assert!((x - 1020.0).abs() < 1e-6);
        assert!((y - 100.0).abs() < 1e-6);
        // 右缘 / 下缘夹进屏内；屏外拖出后仍归一到 0..=1
        assert_eq!(
            panel_origin_from_ratio(1.0, 1.0, 1040.0, 1240.0, screen),
            (1520.0, 200.0)
        );
        let (nx, ny) = normalize_panel_position(9999.0, -620.0, 1040.0, 1240.0, screen);
        assert_eq!((nx, ny), (1.0, 0.0));
        // 副屏（负坐标）：比例仍按所在屏计算
        let left = PanelMonitor {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let (nx, ny) = normalize_panel_position(-1920.0, 0.0, 1040.0, 1040.0, left);
        assert!((nx - 0.270833333).abs() < 1e-6);
        assert!((ny - 0.481481481).abs() < 1e-6);
        // 分辨率变小 / 比例超界：整块留在屏内；面板比屏大贴左上
        assert_eq!(
            panel_origin_from_ratio(
                1.0,
                1.0,
                1040.0,
                1240.0,
                PanelMonitor {
                    x: 0.0,
                    y: 0.0,
                    width: 800.0,
                    height: 600.0
                }
            ),
            (0.0, 0.0)
        );
        assert_eq!(
            panel_origin_from_ratio(f64::NAN, 2.0, 1040.0, 1240.0, screen),
            (760.0, 200.0)
        );
        // 屏幕尺寸非法 / 非有限输入 → 默认中心
        let zero = PanelMonitor {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
        assert_eq!(
            normalize_panel_position(10.0, 10.0, 1040.0, 1240.0, zero),
            (0.5, 0.5)
        );
        assert_eq!(
            normalize_panel_position(f64::NAN, f64::NAN, 1040.0, 1240.0, screen),
            (0.5, 0.5)
        );
    }

    #[test]
    fn last_position_monitor_prefers_current_then_falls_back() {
        assert_eq!(
            pick_last_position_monitor(Some(1), Some(0), Some(0), None, 2),
            Some(1)
        );
        assert_eq!(
            pick_last_position_monitor(Some(9), Some(0), Some(0), None, 2),
            Some(0)
        );
        assert_eq!(
            pick_last_position_monitor(None, Some(1), Some(0), None, 2),
            Some(1)
        );
        assert_eq!(
            pick_last_position_monitor(None, None, Some(1), Some(0), 2),
            Some(1)
        );
        assert_eq!(
            pick_last_position_monitor(None, None, None, Some(1), 2),
            Some(1)
        );
        assert_eq!(
            pick_last_position_monitor(None, None, None, None, 2),
            Some(0)
        );
        assert_eq!(
            pick_last_position_monitor(Some(0), Some(0), Some(0), Some(0), 0),
            None
        );
    }
}
