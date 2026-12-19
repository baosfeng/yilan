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

/// 一类权限的显式申请结果。`requested` 为 true 表示本次确实调用了系统原生申请入口
/// （可能已弹窗）；`state` 是调用返回后立刻读到的状态，用户确认前可能仍为 denied/unknown。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequestOutcome {
    pub requested: bool,
    pub state: &'static str,
}

/// 显式申请一类权限（只应在用户点击「授权」时调用）。
///
/// - `screen_recording`：CGRequestScreenCaptureAccess，系统把本应用登记进屏幕录制列表；
/// - `accessibility`：AXIsProcessTrustedWithOptions + kAXTrustedCheckOptionPrompt，
///   Apple 推荐流程，系统弹提示并登记进辅助功能列表；
/// - `full_disk`：没有原生申请 API，只能深链（requested=false）；
/// - `notifications`：由 desktop 命令层走通知插件，本层只回读（unknown）；
/// - `clipboard` / `autostart` / 未知类型：不适用，返回 None。
pub fn request(kind: &str) -> Option<PermissionRequestOutcome> {
    match kind {
        "screen_recording" => {
            let state = state_of(kind);
            if state == "granted" {
                return Some(PermissionRequestOutcome {
                    requested: false,
                    state,
                });
            }
            #[cfg(target_os = "macos")]
            let requested = {
                let _ = crate::snip::permission::request_screen_recording();
                true
            };
            #[cfg(not(target_os = "macos"))]
            let requested = false;
            Some(PermissionRequestOutcome {
                requested,
                state: state_of(kind),
            })
        }
        "accessibility" => {
            let state = state_of(kind);
            if state == "granted" {
                return Some(PermissionRequestOutcome {
                    requested: false,
                    state,
                });
            }
            let requested = imp::request_accessibility();
            Some(PermissionRequestOutcome {
                requested,
                state: state_of(kind),
            })
        }
        "full_disk" | "notifications" => Some(PermissionRequestOutcome {
            requested: false,
            state: state_of(kind),
        }),
        _ => None,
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

    /// 调 macOS 原生申请入口（会弹系统提示并登记本应用）；返回是否真的发起了申请。
    pub fn request_accessibility() -> bool {
        crate::snip::permission::request_accessibility();
        true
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

    pub fn request_accessibility() -> bool {
        false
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

    #[test]
    fn request_is_only_available_for_permission_kinds() {
        assert!(request("clipboard").is_none());
        assert!(request("autostart").is_none());
        assert!(request("nope").is_none());
    }

    #[test]
    fn full_disk_and_notifications_never_claim_a_native_prompt() {
        let full_disk = request("full_disk").expect("full_disk 属于权限类型");
        assert!(!full_disk.requested);
        assert_eq!(full_disk.state, state_of("full_disk"));
        let notifications = request("notifications").expect("通知由 desktop 层处理");
        assert!(!notifications.requested);
        assert_eq!(notifications.state, "unknown");
    }
}
