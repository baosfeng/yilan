//! 开机自启：登记态以系统为准，偏好只记意图（契约 §6）。
//!
//! 单一登记源：macOS 13+ 的打包应用用 `SMAppService.mainApp`（系统「登录项」，Apple 推荐），
//! macOS 12 与非 `.app` 的开发二进制回退 LaunchAgent；Windows 写 HKCU `Run`；Linux 写 XDG autostart。
//! 早期版本在 macOS 13+ 写下的 LaunchAgent 由 [`migrate`] 在启动时清理，避免登录时启动两份。

use std::path::{Path, PathBuf};

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(any(target_os = "windows", test))]
mod windows;

/// LaunchAgent 标签（与 tauri 的 bundle identifier 同域，便于在登录项里辨认）。
pub const LABEL: &str = "com.baosfeng.yilan.autostart";
/// plist 文件名。
pub const PLIST_FILE: &str = "com.baosfeng.yilan.autostart.plist";
/// `requiresApproval` 时给用户的操作指引（设置页 hint / 权限页 detail 都读 `reason`）。
pub const APPROVAL_HINT: &str = "需在系统设置「通用 → 登录项」中允许「一览」在后台运行";

/// 自启状态：`reason` 只在失败 / 降级时给出，成功为 `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutostartState {
    pub enabled: bool,
    pub reason: Option<String>,
}

impl AutostartState {
    pub fn on() -> Self {
        Self {
            enabled: true,
            reason: None,
        }
    }

    pub fn off() -> Self {
        Self {
            enabled: false,
            reason: None,
        }
    }

    pub fn failed(reason: impl Into<String>) -> Self {
        Self {
            enabled: false,
            reason: Some(reason.into()),
        }
    }
}

/// `SMAppService.status` 的原始值（`SMAppService.h`：0/1/2/3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmStatus {
    NotRegistered,
    Enabled,
    RequiresApproval,
    NotFound,
    Unknown(isize),
}

impl SmStatus {
    pub fn from_raw(raw: isize) -> Self {
        match raw {
            0 => Self::NotRegistered,
            1 => Self::Enabled,
            2 => Self::RequiresApproval,
            3 => Self::NotFound,
            other => Self::Unknown(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NotRegistered => "未登记",
            Self::Enabled => "已开启",
            Self::RequiresApproval => "需要批准",
            Self::NotFound => "未找到",
            Self::Unknown(_) => "未知",
        }
    }
}

/// 把 SMAppService 状态映射成界面态（纯函数）。
///
/// 真机（macOS 27.2.1）实测：从未注册过的 mainApp `status` 返回 3（notFound），
/// 首次注册再注销后才返回 0；所以 `NotFound` 在打包应用里等同未开启，而不是失败。
/// `NotRegistered` / `NotFound` 时若旧 LaunchAgent 仍存活（迁移注册失败），以 LaunchAgent
/// 的实际登记态回显，避免界面说「关」但登录仍会启动。
pub fn sm_status_state(status: SmStatus, legacy: &AutostartState) -> AutostartState {
    match status {
        SmStatus::Enabled => AutostartState::on(),
        SmStatus::RequiresApproval => AutostartState::failed(APPROVAL_HINT),
        SmStatus::NotRegistered | SmStatus::NotFound => legacy.clone(),
        SmStatus::Unknown(raw) => AutostartState::failed(format!("未知的登录项状态（{raw}）")),
    }
}

/// 可执行文件是否位于 `.app/Contents/MacOS` 下（只有打包后的 app 才有 mainApp 登录项）。
pub fn is_app_bundle(exe: &Path) -> bool {
    let Some(bundle) = exe
        .ancestors()
        .skip(1)
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
    else {
        return false;
    };
    let macos = bundle.join("Contents").join("MacOS");
    exe.starts_with(&macos) && exe != macos
}

/// `~/Library/LaunchAgents/com.baosfeng.yilan.autostart.plist`。
pub fn plist_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Library/LaunchAgents").join(PLIST_FILE))
}

/// LaunchAgent plist 文本（纯函数，可单测）。
pub fn launch_agent_plist(program: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
  <key>Label</key>\n\
  <string>{label}</string>\n\
  <key>ProgramArguments</key>\n\
  <array>\n\
    <string>{program}</string>\n\
  </array>\n\
  <key>RunAtLoad</key>\n\
  <true/>\n\
  <key>ProcessType</key>\n\
  <string>Interactive</string>\n\
</dict>\n\
</plist>\n",
        label = LABEL,
        program = xml_escape(program),
    )
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 读系统登记态。
pub fn status() -> AutostartState {
    #[cfg(target_os = "macos")]
    {
        macos::status()
    }
    #[cfg(target_os = "windows")]
    {
        windows::status()
    }
    #[cfg(target_os = "linux")]
    {
        linux::status()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        AutostartState::failed("当前平台未实现开机自启")
    }
}

/// 注册 / 注销；失败时回滚并回显原因。
pub fn set(enabled: bool) -> AutostartState {
    #[cfg(target_os = "macos")]
    {
        macos::set(enabled)
    }
    #[cfg(target_os = "windows")]
    {
        windows::set(enabled)
    }
    #[cfg(target_os = "linux")]
    {
        linux::set(enabled)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = enabled;
        AutostartState::failed("当前平台未实现开机自启")
    }
}

/// 启动时调用一次（幂等）：macOS 13+ 打包应用把旧 LaunchAgent 迁移 / 去重到登录项。
/// 其他平台、macOS 12 与 dev 二进制 no-op。
pub fn migrate() {
    #[cfg(target_os = "macos")]
    {
        macos::migrate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_contains_label_program_and_run_at_load() {
        let plist = launch_agent_plist("/Applications/Yilan.app/Contents/MacOS/yilan");
        assert!(plist.contains(&format!("<string>{LABEL}</string>")));
        assert!(plist.contains("/Applications/Yilan.app/Contents/MacOS/yilan"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        assert!(plist.contains("<true/>"));
    }

    #[test]
    fn plist_escapes_xml_specials() {
        let plist = launch_agent_plist("/tmp/a&b<c>/yilan");
        assert!(plist.contains("/tmp/a&amp;b&lt;c&gt;/yilan"));
        assert!(!plist.contains("/tmp/a&b<c>"));
    }

    #[test]
    fn plist_file_name_matches_label() {
        assert!(PLIST_FILE.starts_with("com.baosfeng.yilan"));
        if let Some(path) = plist_path() {
            assert_eq!(path.file_name().unwrap(), PLIST_FILE);
            assert_eq!(path.parent().unwrap().file_name().unwrap(), "LaunchAgents");
        }
    }

    #[test]
    fn sm_status_maps_enabled_and_requires_approval() {
        let legacy_off = AutostartState::off();
        assert_eq!(
            sm_status_state(SmStatus::Enabled, &legacy_off),
            AutostartState::on()
        );
        let approval = sm_status_state(SmStatus::RequiresApproval, &legacy_off);
        assert!(!approval.enabled);
        assert_eq!(approval.reason.as_deref(), Some(APPROVAL_HINT));
        assert!(approval.reason.unwrap().contains("登录项"));
    }

    #[test]
    fn sm_status_unregistered_is_off_unless_legacy_is_alive() {
        let legacy_off = AutostartState::off();
        assert_eq!(
            sm_status_state(SmStatus::NotRegistered, &legacy_off),
            AutostartState::off()
        );
        // macOS 27.2.1 真机：从未注册过的 mainApp 返回 3（notFound），等同未开启。
        assert_eq!(
            sm_status_state(SmStatus::from_raw(3), &legacy_off),
            AutostartState::off()
        );
        let legacy_on = AutostartState::on();
        assert_eq!(
            sm_status_state(SmStatus::NotRegistered, &legacy_on),
            AutostartState::on()
        );
        assert_eq!(
            sm_status_state(SmStatus::NotFound, &legacy_on),
            AutostartState::on()
        );
        assert!(sm_status_state(SmStatus::Unknown(9), &legacy_off)
            .reason
            .is_some());
    }

    #[test]
    fn sm_status_raw_values_follow_sdk_enum() {
        assert_eq!(SmStatus::from_raw(0), SmStatus::NotRegistered);
        assert_eq!(SmStatus::from_raw(1), SmStatus::Enabled);
        assert_eq!(SmStatus::from_raw(2), SmStatus::RequiresApproval);
        assert_eq!(SmStatus::from_raw(3), SmStatus::NotFound);
        assert_eq!(SmStatus::from_raw(7), SmStatus::Unknown(7));
    }

    #[test]
    fn app_bundle_detection_requires_contents_macos() {
        assert!(is_app_bundle(Path::new(
            "/Applications/一览.app/Contents/MacOS/yilan-desktop"
        )));
        assert!(!is_app_bundle(Path::new(
            "/Users/me/look/target/debug/yilan-desktop"
        )));
        assert!(!is_app_bundle(Path::new("/tmp/look.app/yilan-desktop")));
        assert!(!is_app_bundle(Path::new(
            "/Applications/一览.app/Contents/MacOS"
        )));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn smappservice_class_is_visible_through_runtime_lookup_on_macos13_plus() {
        let output = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .expect("sw_vers 可执行");
        let major = String::from_utf8_lossy(&output.stdout)
            .split('.')
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        if major >= 13 {
            assert!(
                macos::sm_available(),
                "dlopen + AnyClass::get 应能找到 SMAppService"
            );
        }
    }
}
