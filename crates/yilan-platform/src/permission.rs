//! 系统权限快照与深链（契约 §6 权限页 / §7 命令）。
//!
//! 五类：屏幕录制 / 辅助功能 / 剪贴板 / 通知 / 完全磁盘访问。
//! 通知的授权态只能通过 Tauri 通知插件读到，本层给 `unknown`，由 desktop 命令层覆盖。

use serde::Serialize;

use crate::snip::permission::SCREEN_RECORDING_SETTINGS_URL;

pub const ACCESSIBILITY_DEEP_LINK: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
pub const FULL_DISK_DEEP_LINK: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
pub const NOTIFICATIONS_DEEP_LINK: &str =
    "x-apple.systempreferences:com.apple.Notifications-Settings.extension";

/// 一类权限的快照。`state` 取值与前端类型一致：granted / denied / unknown / not_applicable。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionSnapshot {
    pub kind: &'static str,
    pub state: &'static str,
    pub actionable: bool,
    pub deep_link: Option<&'static str>,
}

const KINDS: [&str; 5] = [
    "screen_recording",
    "accessibility",
    "clipboard",
    "notifications",
    "full_disk",
];

/// 深链（冻结字面量；非 macOS 只有屏幕录制有实现，其余仍返回 macOS 链接供展示）。
pub fn deep_link(kind: &str) -> Option<&'static str> {
    match kind {
        "screen_recording" => Some(SCREEN_RECORDING_SETTINGS_URL),
        "accessibility" => Some(ACCESSIBILITY_DEEP_LINK),
        "full_disk" => Some(FULL_DISK_DEEP_LINK),
        "notifications" => Some(NOTIFICATIONS_DEEP_LINK),
        _ => None,
    }
}

/// 五类快照，顺序固定（设置页按此渲染，避免界面与实现两处清单）。
pub fn snapshot() -> Vec<PermissionSnapshot> {
    KINDS
        .iter()
        .map(|kind| PermissionSnapshot {
            kind,
            state: state_of(kind),
            actionable: deep_link(kind).is_some(),
            deep_link: deep_link(kind),
        })
        .collect()
}

/// 打开「隐私与安全性」对应页；未知类型返回 false 且不启动进程。
pub fn open_settings(kind: &str) -> bool {
    let Some(url) = deep_link(kind) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(url)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        false
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::fs::File;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
    }

    pub fn accessibility() -> &'static str {
        if unsafe { AXIsProcessTrusted() } != 0 {
            "granted"
        } else {
            "denied"
        }
    }

    pub fn screen_recording() -> &'static str {
        if crate::snip::permission::screen_recording_granted() {
            "granted"
        } else {
            "denied"
        }
    }

    /// 没有公开 API：读 TCC 库文件，可读即已获完全磁盘访问。
    pub fn full_disk() -> &'static str {
        const TCC: &str = "/Library/Application Support/com.apple.TCC/TCC.db";
        match File::open(TCC) {
            Ok(_) => "granted",
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => "denied",
            Err(_) => "unknown",
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn accessibility() -> &'static str {
        "unknown"
    }

    pub fn screen_recording() -> &'static str {
        "granted"
    }

    pub fn full_disk() -> &'static str {
        "unknown"
    }
}

fn state_of(kind: &str) -> &'static str {
    match kind {
        "screen_recording" => imp::screen_recording(),
        "accessibility" => imp::accessibility(),
        "full_disk" => imp::full_disk(),
        // 没有 TCC 概念；读剪贴板不需要授权（粘贴另需辅助功能）。
        "clipboard" => "not_applicable",
        // 由 desktop 命令层用通知插件覆盖。
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_kinds_in_stable_order() {
        let snapshot = snapshot();
        let kinds: Vec<&str> = snapshot.iter().map(|item| item.kind).collect();
        assert_eq!(kinds, KINDS);
        assert_eq!(snapshot.len(), 5);
    }

    #[test]
    fn deep_links_are_frozen_literals() {
        assert_eq!(
            deep_link("screen_recording"),
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        );
        assert_eq!(deep_link("accessibility"), Some(ACCESSIBILITY_DEEP_LINK));
        assert_eq!(deep_link("full_disk"), Some(FULL_DISK_DEEP_LINK));
        assert_eq!(deep_link("nope"), None);
    }

    #[test]
    fn unknown_kind_does_not_launch_anything() {
        assert!(!open_settings("nope"));
        assert!(!open_settings(""));
    }

    #[test]
    fn clipboard_is_not_applicable_and_non_actionable() {
        let item = snapshot()
            .into_iter()
            .find(|item| item.kind == "clipboard")
            .unwrap();
        assert_eq!(item.state, "not_applicable");
        assert!(!item.actionable);
        assert_eq!(item.deep_link, None);
    }
}
