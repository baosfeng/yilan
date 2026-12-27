//! 热键预检命令（M24 · D4）：候选键位 + 当前设置 → 保留键原因 + 冲突列表。
//!
//! 纯判定在 `yilan_core::snip::hotkey_conflict`；本文件只把候选键位与当前设置拼成命令入参，
//! 并提供注册失败时两类原因（被其他应用占用 / 与应用内热键冲突）的纯函数。

use std::sync::Arc;

use serde::Serialize;
use tauri::State;
use yilan_core::settings2::features::{Hotkey as ClipboardHotkey, SnipHotkeys};
use yilan_core::snip::hotkey_conflict::{
    configured_hotkeys, conflict_matrix, in_app_conflict_reason, reserved_reason, HotkeyConflict,
    HotkeyGroup, NamedHotkey,
};

use crate::settings::SettingsStore;

/// `hotkey_precheck` 的返回：候选键位是否命中系统保留键 + 冲突列表（涉及候选 + 全量矩阵）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyPrecheckResult {
    /// 实际参与检查的热键 id（`clipboard` / 截图动作 slug；未知 id 归一为 `candidate`）。
    pub id: String,
    /// 候选键位命中系统保留键时的中文原因。
    pub reserved_reason: Option<String>,
    /// 只涉及候选键位的冲突（录制时即时提示用）。
    pub conflicts: Vec<HotkeyConflict>,
    /// 替换候选项后 7 个热键的全量冲突矩阵。
    pub matrix: Vec<HotkeyConflict>,
}

/// 纯函数：候选键位 `candidate` 替换 `id` 对应热键后，预检保留键 + 冲突。
pub fn precheck(
    id: &str,
    candidate: &str,
    snip: &SnipHotkeys,
    clipboard: &ClipboardHotkey,
) -> HotkeyPrecheckResult {
    let mut list = configured_hotkeys(snip, clipboard);
    let resolved_id = if let Some(entry) = list.iter_mut().find(|entry| entry.id == id) {
        entry.chord = candidate.to_string();
        entry.id.clone()
    } else {
        list.push(NamedHotkey::new(
            "candidate",
            "候选键位",
            HotkeyGroup::Snip,
            candidate,
        ));
        "candidate".to_string()
    };
    let matrix = conflict_matrix(&list);
    let conflicts = matrix
        .iter()
        .filter(|conflict| conflict.id == resolved_id)
        .cloned()
        .collect();
    HotkeyPrecheckResult {
        id: resolved_id,
        reserved_reason: reserved_reason(candidate).map(str::to_string),
        conflicts,
        matrix,
    }
}

/// 注册失败时应用内冲突的 detail（duplicate）：命中则返回「与应用内热键冲突：…，未注册」。
pub fn in_app_duplicate_detail(conflicts: &[HotkeyConflict], id: &str) -> Option<String> {
    in_app_conflict_reason(conflicts, id).map(|reason| format!("{reason}，未注册"))
}

/// 注册失败时被其他应用占用的 detail（occupied）。
pub fn occupied_detail(error: &str) -> String {
    format!("被其他应用占用：注册失败（{error}）")
}

/// 供前端即时预检：候选键位 spec + 当前设置 / 热键 → 保留键原因 + 冲突列表。
/// `snip` / `clipboard` 省略时读取当前设置。
#[tauri::command]
pub fn hotkey_precheck(
    candidate: String,
    id: String,
    snip: Option<SnipHotkeys>,
    clipboard: Option<ClipboardHotkey>,
    settings: State<'_, Arc<SettingsStore>>,
) -> HotkeyPrecheckResult {
    let current = settings.current();
    precheck(
        &id,
        &candidate,
        snip.as_ref().unwrap_or(&current.snip.hotkey),
        clipboard.as_ref().unwrap_or(&current.clipboard.hotkey),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::snip::hotkey_conflict::ConflictKind;

    #[test]
    fn precheck_reports_duplicate_conflict_for_candidate() {
        let result = precheck(
            "window",
            "ctrl+shift+s",
            &SnipHotkeys::default(),
            &ClipboardHotkey::default(),
        );
        assert_eq!(result.id, "window");
        assert!(result.reserved_reason.is_none());
        assert!(result
            .conflicts
            .iter()
            .any(|conflict| conflict.kind == ConflictKind::Duplicate
                && conflict.reason.contains("区域截图")));
        assert!(result
            .matrix
            .iter()
            .any(|conflict| conflict.id == "region" && conflict.kind == ConflictKind::Duplicate));
    }

    #[test]
    fn precheck_reports_reserved_reason_and_conflict() {
        let result = precheck(
            "pin",
            "cmd+shift+3",
            &SnipHotkeys::default(),
            &ClipboardHotkey::default(),
        );
        let reason = result.reserved_reason.as_deref().unwrap_or("");
        assert!(reason.contains("截取整个屏幕"), "{reason}");
        let reserved = result
            .conflicts
            .iter()
            .find(|conflict| conflict.kind == ConflictKind::Reserved)
            .expect("保留键冲突");
        assert_eq!(
            reserved.display, "⇧⌘3",
            "展示串顺序与 formatHotkey / Chord::label 一致（⌃⌥⇧⌘）"
        );
    }

    #[test]
    fn precheck_detects_cross_group_conflict_with_clipboard() {
        let clipboard = ClipboardHotkey {
            modifiers: vec!["ctrl".into(), "shift".into()],
            key: "s".into(),
        };
        let result = precheck(
            "clipboard",
            "ctrl+shift+s",
            &SnipHotkeys::default(),
            &clipboard,
        );
        assert!(result
            .conflicts
            .iter()
            .any(|conflict| conflict.kind == ConflictKind::Cross
                && conflict.reason.contains("区域截图")));
    }

    #[test]
    fn precheck_uses_supplied_settings_and_handles_unknown_id() {
        let snip = SnipHotkeys {
            pin: "meta+shift+3".into(),
            ..SnipHotkeys::default()
        };
        let result = precheck("bogus", "ctrl+shift+o", &snip, &ClipboardHotkey::default());
        assert_eq!(result.id, "candidate");
        assert!(result
            .matrix
            .iter()
            .any(|conflict| conflict.id == "pin" && conflict.kind == ConflictKind::Reserved));
        assert!(result
            .conflicts
            .iter()
            .any(|conflict| conflict.kind == ConflictKind::Duplicate
                && conflict.reason.contains("识别文字")));
    }

    #[test]
    fn failure_details_distinguish_in_app_conflict_from_occupied() {
        let result = precheck(
            "window",
            "ctrl+shift+s",
            &SnipHotkeys::default(),
            &ClipboardHotkey::default(),
        );
        let duplicate =
            in_app_duplicate_detail(&result.matrix, "window").expect("duplicate detail");
        assert!(duplicate.contains("与应用内热键冲突"), "{duplicate}");
        assert!(duplicate.contains("区域截图"), "{duplicate}");
        assert!(duplicate.ends_with("未注册"));
        assert!(in_app_duplicate_detail(&[], "window").is_none());
        let occupied = occupied_detail("RegisterHotKey failed");
        assert!(occupied.contains("被其他应用占用"), "{occupied}");
        assert!(!occupied.contains("应用内热键冲突"));
    }
}
