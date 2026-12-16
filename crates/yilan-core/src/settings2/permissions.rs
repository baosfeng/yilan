//! 系统权限页的五类授权快照归一（M14.1）。
//!
//! 平台层只给原始快照（可能缺项 / 多出完全磁盘访问 / 通知态由 desktop 覆盖）；
//! 这里统一顺序、强制剪贴板为「无需授权」，并把开机自启折成第五类。

use serde::{Deserialize, Serialize};

/// 权限页固定顺序的五类：屏幕录制 / 辅助功能 / 通知 / 剪贴板 / 开机自启。
pub const KINDS: [&str; 5] = [
    "screen_recording",
    "accessibility",
    "notifications",
    "clipboard",
    "autostart",
];

/// 开机自启在系统设置里的入口（macOS 13+ 登录项与扩展）。
pub const AUTOSTART_DEEP_LINK: &str =
    "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";

/// 平台返回的一条原始权限状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionInput {
    pub kind: String,
    pub state: String,
    pub actionable: bool,
    pub deep_link: Option<String>,
}

/// 归一后的权限页行（命令层直接序列化返回，camelCase）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRow {
    pub kind: String,
    pub state: String,
    pub actionable: bool,
    pub deep_link: Option<String>,
    /// 拿不到 / 降级的补充原因（如自启登记失败）；正常为 None。
    pub detail: Option<String>,
}

fn canonical_state(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "granted" => "granted",
        "denied" => "denied",
        "not_applicable" => "not_applicable",
        _ => "unknown",
    }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// 归一：顺序固定为 [`KINDS`]，缺项与未知状态一律 `unknown`（界面显示「—」）；
/// 剪贴板永远 `not_applicable` 且没有深链；开机自启由系统登记态决定。
pub fn normalize(
    raw: &[PermissionInput],
    autostart: Option<bool>,
    autostart_detail: Option<&str>,
) -> Vec<PermissionRow> {
    KINDS
        .iter()
        .map(|kind| match *kind {
            "clipboard" => PermissionRow {
                kind: (*kind).to_string(),
                state: "not_applicable".to_string(),
                actionable: false,
                deep_link: None,
                detail: None,
            },
            "autostart" => PermissionRow {
                kind: (*kind).to_string(),
                state: match autostart {
                    Some(true) => "granted",
                    Some(false) => "denied",
                    None => "unknown",
                }
                .to_string(),
                actionable: true,
                deep_link: Some(AUTOSTART_DEEP_LINK.to_string()),
                detail: non_empty(autostart_detail),
            },
            _ => {
                let found = raw.iter().find(|item| item.kind == *kind);
                let state = found
                    .map(|item| canonical_state(&item.state))
                    .unwrap_or("unknown");
                let deep_link = found.and_then(|item| non_empty(item.deep_link.as_deref()));
                PermissionRow {
                    kind: (*kind).to_string(),
                    state: state.to_string(),
                    actionable: found.is_some_and(|item| item.actionable) || deep_link.is_some(),
                    deep_link,
                    detail: None,
                }
            }
        })
        .collect()
}

/// 五类里能打开系统设置的深链；未知 kind 返回 None。
pub fn deep_link(kind: &str) -> Option<&'static str> {
    match kind {
        // 前四类的字面量与 `yilan_platform::permission::deep_link` 同值；core 不依赖 platform。
        "screen_recording" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        }
        "accessibility" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        }
        "notifications" => {
            Some("x-apple.systempreferences:com.apple.Notifications-Settings.extension")
        }
        "autostart" => Some(AUTOSTART_DEEP_LINK),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(
        kind: &str,
        state: &str,
        actionable: bool,
        deep_link: Option<&str>,
    ) -> PermissionInput {
        PermissionInput {
            kind: kind.to_string(),
            state: state.to_string(),
            actionable,
            deep_link: deep_link.map(str::to_string),
        }
    }

    fn full_raw() -> Vec<PermissionInput> {
        vec![
            input(
                "screen_recording",
                "granted",
                true,
                Some(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
                ),
            ),
            input(
                "accessibility",
                "denied",
                true,
                Some(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                ),
            ),
            input("notifications", "granted", true, Some("notif-link")),
            input("clipboard", "granted", true, Some("bogus-link")),
            input("full_disk", "granted", true, Some("fd-link")),
        ]
    }

    #[test]
    fn keeps_five_fixed_kinds_in_order_and_drops_full_disk() {
        let rows = normalize(&full_raw(), Some(true), None);
        let kinds: Vec<&str> = rows.iter().map(|row| row.kind.as_str()).collect();
        assert_eq!(kinds, KINDS);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].state, "granted");
        assert_eq!(rows[1].state, "denied");
        assert_eq!(rows[2].state, "granted");
        assert_eq!(rows[3].state, "not_applicable");
        assert!(!rows[3].actionable);
        assert_eq!(rows[3].deep_link, None);
        assert_eq!(rows[4].state, "granted");
        assert_eq!(rows[4].deep_link.as_deref(), Some(AUTOSTART_DEEP_LINK));
        assert!(!kinds.contains(&"full_disk"));
    }

    #[test]
    fn missing_and_unrecognized_states_become_unknown() {
        let raw = vec![input("screen_recording", "maybe", false, None)];
        let rows = normalize(&raw, None, Some("launchctl 不可用"));
        let state = |kind: &str| rows.iter().find(|row| row.kind == kind).unwrap();
        assert_eq!(state("screen_recording").state, "unknown");
        assert!(!state("screen_recording").actionable);
        assert_eq!(state("accessibility").state, "unknown", "缺项不编造");
        assert_eq!(state("notifications").state, "unknown");
        assert_eq!(state("clipboard").state, "not_applicable");
        assert_eq!(state("autostart").state, "unknown");
        assert_eq!(
            state("autostart").detail.as_deref(),
            Some("launchctl 不可用")
        );
        assert_eq!(
            state("autostart").deep_link.as_deref(),
            Some(AUTOSTART_DEEP_LINK)
        );
    }

    #[test]
    fn autostart_off_is_denied_and_blank_detail_is_dropped() {
        let rows = normalize(&full_raw(), Some(false), Some("   "));
        let autostart = rows.iter().find(|row| row.kind == "autostart").unwrap();
        assert_eq!(autostart.state, "denied");
        assert_eq!(autostart.detail, None);
    }

    #[test]
    fn deep_links_cover_the_five_kinds_and_reject_unknown() {
        for kind in KINDS {
            if kind == "clipboard" {
                assert_eq!(deep_link(kind), None, "剪贴板无需授权，无深链");
            } else {
                assert!(deep_link(kind).is_some(), "{kind} 应有深链");
            }
        }
        assert_eq!(deep_link("nope"), None);
        assert_eq!(deep_link("full_disk"), None);
    }
}
