//! 开机自启：登记态以系统为准，偏好只记意图（契约 §6）。
//!
//! macOS 选 **LaunchAgent**（`~/Library/LaunchAgents/<label>.plist` + `launchctl bootstrap gui/<uid>`），
//! 不选 `SMAppService`：后者要求 app bundling 与签名配置，dev / 未签名构建上注册必失败；
//! LaunchAgent 是文件级登记，注册、读取、回滚都能在真机实测（契约 §11 第 3 条的待验证项按此落地）。

use std::path::PathBuf;

/// LaunchAgent 标签（与 tauri 的 bundle identifier 同域，便于在登录项里辨认）。
pub const LABEL: &str = "com.baosfeng.yilan.autostart";
/// plist 文件名。
pub const PLIST_FILE: &str = "com.baosfeng.yilan.autostart.plist";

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

/// `~/Library/LaunchAgents/com.baosfeng.yilan.autostart.plist`。
pub fn plist_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Library/LaunchAgents").join(PLIST_FILE))
}

/// LaunchAgent plist 文本（纯函数，可单测）。
pub fn launch_agent_plist(program: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n
<plist version=\"1.0\">\n
<dict>\n
  <key>Label</key>\n
  <string>{label}</string>\n
  <key>ProgramArguments</key>\n
  <array>\n
    <string>{program}</string>\n
  </array>\n
  <key>RunAtLoad</key>\n
  <true/>\n
  <key>ProcessType</key>\n
  <string>Interactive</string>\n
</dict>\n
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

#[cfg(target_os = "macos")]
mod imp {
    use super::{launch_agent_plist, plist_path, AutostartState, LABEL};
    use std::fs;
    use std::process::Command;

    fn domain() -> String {
        format!("gui/{}", unsafe { libc::getuid() })
    }

    fn launchctl(args: &[&str]) -> Result<std::process::Output, String> {
        Command::new("launchctl")
            .args(args)
            .output()
            .map_err(|err| format!("launchctl 调用失败：{err}"))
    }

    pub fn status() -> AutostartState {
        let Some(path) = plist_path() else {
            return AutostartState::failed("拿不到 LaunchAgents 目录");
        };
        let target = format!("{}/{}", domain(), LABEL);
        match launchctl(&["print", &target]) {
            Ok(output) if output.status.success() => AutostartState::on(),
            Ok(_) if path.exists() => AutostartState::failed("LaunchAgent 已写盘但未加载"),
            Ok(_) => AutostartState::off(),
            Err(err) => AutostartState::failed(err),
        }
    }

    pub fn set(enabled: bool) -> AutostartState {
        let Some(path) = plist_path() else {
            return AutostartState::failed("拿不到 LaunchAgents 目录");
        };
        let target = format!("{}/{}", domain(), LABEL);
        if !enabled {
            let _ = launchctl(&["bootout", &target]);
            if let Err(err) = fs::remove_file(&path) {
                if path.exists() {
                    return AutostartState::failed(format!("删除 LaunchAgent 失败：{err}"));
                }
            }
            return AutostartState::off();
        }

        let program = match std::env::current_exe() {
            Ok(path) => path.to_string_lossy().to_string(),
            Err(err) => return AutostartState::failed(format!("拿不到可执行文件路径：{err}")),
        };
        if let Some(dir) = path.parent() {
            if let Err(err) = fs::create_dir_all(dir) {
                return AutostartState::failed(format!("创建 LaunchAgents 目录失败：{err}"));
            }
        }
        if let Err(err) = fs::write(&path, launch_agent_plist(&program)) {
            return AutostartState::failed(format!("写 LaunchAgent 失败：{err}"));
        }
        let path_text = path.to_string_lossy().to_string();
        let bootstrapped = matches!(launchctl(&["bootstrap", &domain(), &path_text]), Ok(output) if output.status.success());
        if !bootstrapped {
            // 旧式 `load` 作为兜底（bootstrap 在较早系统上不可用）。
            let loaded = matches!(launchctl(&["load", "-w", &path_text]), Ok(output) if output.status.success());
            if !loaded {
                let _ = fs::remove_file(&path);
                return AutostartState::failed("系统拒绝注册自启，已回滚");
            }
        }
        match status() {
            state if state.enabled => state,
            _ => {
                let _ = fs::remove_file(&path);
                AutostartState::failed("注册后读不到系统登记态，已回滚")
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::AutostartState;

    pub fn status() -> AutostartState {
        AutostartState::failed("当前平台未实现开机自启")
    }

    pub fn set(_enabled: bool) -> AutostartState {
        AutostartState::failed("当前平台未实现开机自启")
    }
}

/// 读系统登记态。
pub fn status() -> AutostartState {
    imp::status()
}

/// 注册 / 注销；失败时回滚并回显原因。
pub fn set(enabled: bool) -> AutostartState {
    imp::set(enabled)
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
}
