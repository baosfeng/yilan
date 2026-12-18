//! v1 类型适配：M1 菜单栏与 M3 剪贴板命令仍用旧结构，这里做双向映射。
//!
//! 唯一真源仍是 [`SettingsStore`]；适配层不单独维护状态，也不改变写入顺序。

use yilan_core::clipboard::{ClipSettings, Hotkey};
use yilan_core::menubar::{parse_enabled, MenubarConfig};
use yilan_core::settings2::features::Hotkey as V2Hotkey;
use yilan_core::settings2::{ClipboardSettings, SettingsV2};

use super::SettingsStore;

impl SettingsStore {
    // ---- M3 剪贴板兼容（旧类型 ↔ v2 段） ----

    pub fn current_clipboard(&self) -> ClipSettings {
        let current = self.current();
        clip_from_v2(&current.clipboard)
    }

    pub fn update_clipboard(&self, clipboard: ClipSettings) -> ClipSettings {
        let clipboard = clipboard.normalized();
        let mut next = self.current();
        next.clipboard.capture_mode = clipboard.capture_mode.clone();
        next.clipboard.paused = clipboard.paused;
        next.clipboard.paused_until = clipboard.paused_until;
        next.clipboard.hotkey = V2Hotkey {
            modifiers: clipboard.hotkey.modifiers.clone(),
            key: clipboard.hotkey.key.clone(),
        };
        next.clipboard.max_items = clipboard.max_items;
        next.clipboard.retention_days = clipboard.retention_days;
        next.clipboard.max_bytes = clipboard.max_bytes;
        next.clipboard.ignored_bundle_ids = clipboard.ignored_bundle_ids.clone();
        next.clipboard.sort_mode = clipboard.sort_mode.clone();
        next.clipboard.pin_to = clipboard.pin_to.clone();
        next.clipboard.ignored_patterns = clipboard.ignored_patterns.clone();
        next.clipboard.quick_mode_enabled = clipboard.quick_mode_enabled;
        next.clipboard.show_special_symbols = clipboard.show_special_symbols;
        next.clipboard.link_preview_enabled = clipboard.link_preview_enabled;
        next.clipboard.lock_enabled = clipboard.lock_enabled;
        next.clipboard.lock_timeout_secs = clipboard.lock_timeout_secs;
        match self.replace(next) {
            Ok(_) => clipboard,
            Err(err) => {
                eprintln!("yilan: 保存剪贴板设置失败 {err}");
                self.current_clipboard()
            }
        }
    }

    // ---- M1 菜单栏兼容 ----

    pub fn menubar_config(&self) -> MenubarConfig {
        let current = self.current();
        MenubarConfig {
            enabled: parse_enabled(&current.menu_bar.metrics),
            unit_compact: current.menu_bar.unit_style == "short",
        }
    }

    pub fn update_menubar(&self, config: MenubarConfig) -> SettingsV2 {
        let metrics: Vec<String> = config
            .enabled
            .iter()
            .map(|id| id.as_str().to_string())
            .collect();
        let mut next = self.current();
        next.menu_bar.metrics = metrics;
        next.menu_bar.unit_style = if config.unit_compact { "short" } else { "full" }.to_string();
        next.settings.order.menu_bar.metrics = next.menu_bar.metrics.clone();
        match self.replace(next) {
            Ok(saved) => saved,
            Err(err) => {
                eprintln!("yilan: 保存菜单栏设置失败 {err}");
                self.current()
            }
        }
    }
}

fn clip_from_v2(value: &ClipboardSettings) -> ClipSettings {
    ClipSettings {
        capture_mode: value.capture_mode.clone(),
        paused: value.paused,
        paused_until: value.paused_until,
        hotkey: Hotkey {
            modifiers: value.hotkey.modifiers.clone(),
            key: value.hotkey.key.clone(),
        },
        max_items: value.max_items,
        retention_days: value.retention_days,
        max_bytes: value.max_bytes,
        ignored_bundle_ids: value.ignored_bundle_ids.clone(),
        sort_mode: value.sort_mode.clone(),
        pin_to: value.pin_to.clone(),
        ignored_patterns: value.ignored_patterns.clone(),
        quick_mode_enabled: value.quick_mode_enabled,
        show_special_symbols: value.show_special_symbols,
        link_preview_enabled: value.link_preview_enabled,
        lock_enabled: value.lock_enabled,
        lock_timeout_secs: value.lock_timeout_secs,
    }
}
