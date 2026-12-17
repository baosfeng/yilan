//! 剪贴板、截图与贴图、局域网互传（契约 §2 第 26–58 行）。

use serde::{Deserialize, Serialize};

use super::{clamp_f64, clamp_i64, dedupe_trim, non_negative_or, one_of, positive_or, Normalize};

/// 采集模式白名单（与 `clipboard::CaptureMode` 字面量一致）。
pub const CAPTURE_MODES: [&str; 2] = ["polling", "on_demand"];
pub const PANEL_POSITIONS: [&str; 3] = ["cursorScreen", "mainScreen", "activeWindow"];
pub const PANEL_HEIGHT_LAYOUTS: [&str; 3] = ["standard", "compact", "tall"];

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
    }
}

pub const SAVE_FORMATS: [&str; 2] = ["png", "jpeg"];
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
            position: "top".into(),
            pinned: false,
            actions: Vec::new(),
            order: Vec::new(),
            hidden: Vec::new(),
        }
    }
}

impl Normalize for ToolbarSettings {
    fn normalize(&mut self) {
        one_of(&mut self.position, &TOOLBAR_POSITIONS, "top");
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
    pub pin_default_alpha: f64,
    pub pin_recoverable_count: i64,
    pub pin_display_image_files: bool,
    pub ocr_pin_result: bool,
    pub toolbar: ToolbarSettings,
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
            pin_default_alpha: 1.0,
            pin_recoverable_count: 1,
            pin_display_image_files: true,
            ocr_pin_result: false,
            toolbar: ToolbarSettings::default(),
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
        self.pin_default_alpha = clamp_f64(self.pin_default_alpha, 0.0, 1.0, 1.0);
        self.pin_recoverable_count = clamp_i64(self.pin_recoverable_count, 1, 10);
        self.toolbar.normalize();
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
}
