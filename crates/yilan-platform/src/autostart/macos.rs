//! macOS 自启：macOS 13+ 打包应用用 `SMAppService.mainApp`（系统「登录项」），
//! macOS 12 与非 `.app` 的开发二进制回退 LaunchAgent。

/// 从 `launchctl print gui/<uid>/<label>` 的输出里取 job 的 PID（纯函数，可单测）。
pub fn parse_launchctl_pid(text: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        line.trim()
            .strip_prefix("pid = ")?
            .trim()
            .parse::<u32>()
            .ok()
    })
}

#[cfg(target_os = "macos")]
mod imp {
    use super::parse_launchctl_pid;
    use crate::autostart::{
        is_app_bundle, launch_agent_plist, plist_path, sm_status_state, AutostartState, SmStatus,
        APPROVAL_HINT, LABEL,
    };
    use std::fs;
    use std::process::{Command, Output};

    fn domain() -> String {
        format!("gui/{}", unsafe { libc::getuid() })
    }

    fn target() -> String {
        format!("{}/{}", domain(), LABEL)
    }

    fn launchctl(args: &[&str]) -> Result<Output, String> {
        Command::new("launchctl")
            .args(args)
            .output()
            .map_err(|err| format!("launchctl 调用失败：{err}"))
    }

    fn print_job() -> Option<String> {
        match launchctl(&["print", &target()]) {
            Ok(output) if output.status.success() => {
                Some(String::from_utf8_lossy(&output.stdout).into_owned())
            }
            _ => None,
        }
    }

    fn legacy_loaded() -> bool {
        print_job().is_some()
    }

    /// 当前进程是否就是旧 LaunchAgent job 的主进程。
    fn legacy_runs_self() -> bool {
        print_job()
            .and_then(|text| parse_launchctl_pid(&text))
            .is_some_and(|pid| pid == std::process::id())
    }

    /// 旧 LaunchAgent 登记态。plist 已删时按关闭回报：job 可能还在本次会话内存中，
    /// 但下次登录不会再加载。
    fn legacy_state() -> AutostartState {
        let Some(path) = plist_path() else {
            return AutostartState::failed("拿不到 LaunchAgents 目录");
        };
        if !path.exists() {
            return AutostartState::off();
        }
        match launchctl(&["print", &target()]) {
            Ok(output) if output.status.success() => AutostartState::on(),
            Ok(_) => AutostartState::failed("LaunchAgent 已写盘但未加载"),
            Err(err) => AutostartState::failed(err),
        }
    }

    fn legacy_set(enabled: bool) -> AutostartState {
        let Some(path) = plist_path() else {
            return AutostartState::failed("拿不到 LaunchAgents 目录");
        };
        if !enabled {
            // 当前实例若正是由该 job 启动，bootout 会杀掉自己：只删 plist，下次登录即不再加载。
            if legacy_loaded() && !legacy_runs_self() {
                let _ = launchctl(&["bootout", &target()]);
            }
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
        let bootstrapped = matches!(
            launchctl(&["bootstrap", &domain(), &path_text]),
            Ok(output) if output.status.success()
        );
        if !bootstrapped {
            // 旧式 `load` 作为兜底（bootstrap 在较早系统上不可用）。
            let loaded = matches!(
                launchctl(&["load", "-w", &path_text]),
                Ok(output) if output.status.success()
            );
            if !loaded {
                let _ = fs::remove_file(&path);
                return AutostartState::failed("系统拒绝注册自启，已回滚");
            }
        }
        match legacy_state() {
            state if state.enabled => state,
            _ => {
                let _ = fs::remove_file(&path);
                AutostartState::failed("注册后读不到系统登记态，已回滚")
            }
        }
    }

    /// 清掉旧 LaunchAgent（bootout + 删 plist）。若当前进程就是该 job 的主进程，跳过 bootout
    /// （否则会 SIGTERM 自己），只删 plist 让它下次登录不再加载。
    fn cleanup_legacy() -> Result<(), String> {
        let Some(path) = plist_path() else {
            return Err("拿不到 LaunchAgents 目录".into());
        };
        let mut errors = Vec::new();
        if legacy_loaded() && !legacy_runs_self() {
            match launchctl(&["bootout", &target()]) {
                Ok(output) if output.status.success() => {}
                Ok(output) => errors.push(format!("bootout 退出码 {:?}", output.status.code())),
                Err(err) => errors.push(err),
            }
        }
        if path.exists() {
            if let Err(err) = fs::remove_file(&path) {
                if path.exists() {
                    errors.push(format!("删除 LaunchAgent 失败：{err}"));
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!("清理旧 LaunchAgent：{}", errors.join("；")))
        }
    }

    fn in_app_bundle() -> bool {
        std::env::current_exe()
            .ok()
            .is_some_and(|exe| is_app_bundle(&exe))
    }

    /// 仅打包后的 app（macOS 13+）走 SMAppService；dev 二进制与 macOS 12 维持 LaunchAgent。
    fn use_sm() -> bool {
        sm::available() && in_app_bundle()
    }

    pub fn status() -> AutostartState {
        if use_sm() {
            sm_status_state(sm::status(), &legacy_state())
        } else {
            legacy_state()
        }
    }

    pub fn set(enabled: bool) -> AutostartState {
        if use_sm() {
            set_sm(enabled)
        } else {
            legacy_set(enabled)
        }
    }

    fn set_sm(enabled: bool) -> AutostartState {
        let before = sm::status();
        if enabled {
            let result = enable_sm(before);
            if result.reason.is_none() || result.reason.as_deref() == Some(APPROVAL_HINT) {
                // 登录项已是唯一登记源（含 requiresApproval 的待批准态）→ 清掉旧 LaunchAgent。
                if let Err(err) = cleanup_legacy() {
                    eprintln!("yilan: {err}");
                }
            }
            return result;
        }

        let result = match before {
            SmStatus::Enabled | SmStatus::RequiresApproval => sm::unregister(),
            SmStatus::NotRegistered | SmStatus::NotFound => Ok(()),
            SmStatus::Unknown(raw) => {
                return AutostartState::failed(format!("未知的登录项状态（{raw}）"));
            }
        };
        // 用户明确关闭：顺手清掉旧 LaunchAgent，避免旧登记继续拉起。
        if let Err(err) = cleanup_legacy() {
            eprintln!("yilan: {err}");
        }
        let after = sm::status();
        if matches!(after, SmStatus::Enabled | SmStatus::RequiresApproval) {
            return AutostartState::failed(format!(
                "注销登录项失败：{}",
                result.err().unwrap_or_else(|| "系统登记态未变化".into())
            ));
        }
        AutostartState::off()
    }

    fn enable_sm(before: SmStatus) -> AutostartState {
        match before {
            SmStatus::Enabled => return AutostartState::on(),
            SmStatus::RequiresApproval => return AutostartState::failed(APPROVAL_HINT),
            SmStatus::Unknown(raw) => {
                return AutostartState::failed(format!("未知的登录项状态（{raw}）"));
            }
            SmStatus::NotRegistered | SmStatus::NotFound => {}
        }
        if let Err(err) = sm::register() {
            // 并发注册或已登记时 registerAndReturnError 报 AlreadyRegistered：以系统状态为准。
            return match sm::status() {
                SmStatus::Enabled => AutostartState::on(),
                SmStatus::RequiresApproval => AutostartState::failed(APPROVAL_HINT),
                _ => AutostartState::failed(format!("注册登录项失败：{err}")),
            };
        }
        match sm::status() {
            SmStatus::Enabled => AutostartState::on(),
            SmStatus::RequiresApproval => AutostartState::failed(APPROVAL_HINT),
            other => {
                let _ = sm::unregister();
                AutostartState::failed(format!(
                    "注册后读不到登录项登记态（{}），已回滚",
                    other.label()
                ))
            }
        }
    }

    /// 启动时调用一次：把旧 LaunchAgent 迁移 / 去重到 SMAppService.mainApp。
    pub fn migrate() {
        if !use_sm() {
            return;
        }
        match sm::status() {
            SmStatus::Enabled | SmStatus::RequiresApproval => {
                // SMAppService 是唯一登记源：同时存在旧 LaunchAgent 时清掉它。
                if let Err(err) = cleanup_legacy() {
                    eprintln!("yilan: {err}");
                }
            }
            SmStatus::NotRegistered | SmStatus::NotFound => {
                let has_plist = plist_path().is_some_and(|path| path.exists());
                if !legacy_loaded() {
                    if has_plist {
                        // 残留的旧 plist：没有人加载它，删掉以免下次登录又启动一份。
                        if let Err(err) = cleanup_legacy() {
                            eprintln!("yilan: {err}");
                        }
                    }
                    return;
                }
                // 旧版只写过 LaunchAgent：保留用户「开启」意图，先登记登录项，成功后再移除旧登记；
                // 失败则旧登记继续作为唯一来源。
                match sm::register() {
                    Ok(()) => match sm::status() {
                        SmStatus::Enabled | SmStatus::RequiresApproval => {
                            if let Err(err) = cleanup_legacy() {
                                eprintln!("yilan: {err}");
                            }
                        }
                        other => eprintln!(
                            "yilan: 迁移后登录项状态为{}，保留旧 LaunchAgent",
                            other.label()
                        ),
                    },
                    Err(err) => {
                        eprintln!("yilan: 迁移旧 LaunchAgent 到登录项失败，保留旧登记：{err}");
                    }
                }
            }
            SmStatus::Unknown(raw) => {
                eprintln!("yilan: 未知的登录项状态（{raw}），跳过自启迁移");
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn sm_available() -> bool {
        sm::available()
    }

    /// ServiceManagement 不链接进二进制，运行时 dlopen 后按类名查找：macOS 12 没有该类 → 回退 LaunchAgent，
    /// 应用仍能正常启动。
    mod sm {
        use objc2::msg_send;
        use objc2::runtime::{AnyClass, AnyObject};
        use std::sync::OnceLock;

        use crate::autostart::SmStatus;

        pub fn available() -> bool {
            static AVAILABLE: OnceLock<bool> = OnceLock::new();
            *AVAILABLE.get_or_init(|| unsafe {
                let handle = libc::dlopen(
                    c"/System/Library/Frameworks/ServiceManagement.framework/ServiceManagement"
                        .as_ptr(),
                    libc::RTLD_LAZY | libc::RTLD_GLOBAL,
                );
                !handle.is_null() && AnyClass::get(c"SMAppService").is_some()
            })
        }

        /// `[SMAppService mainAppService]`：+0 返回，retain 到进程结束，
        /// 避免在工作线程（无 autorelease pool）上被提前回收。
        unsafe fn main_service() -> Option<*mut AnyObject> {
            let class = AnyClass::get(c"SMAppService")?;
            let service: *mut AnyObject = msg_send![class, mainAppService];
            if service.is_null() {
                return None;
            }
            let _: *mut AnyObject = msg_send![service, retain];
            Some(service)
        }

        unsafe fn error_text(error: *mut AnyObject) -> String {
            if error.is_null() {
                return "未知错误".into();
            }
            let code: isize = msg_send![error, code];
            let description: *mut AnyObject = msg_send![error, localizedDescription];
            let text = if description.is_null() {
                String::new()
            } else {
                let utf8: *const std::os::raw::c_char = msg_send![description, UTF8String];
                if utf8.is_null() {
                    String::new()
                } else {
                    std::ffi::CStr::from_ptr(utf8)
                        .to_string_lossy()
                        .trim()
                        .to_string()
                }
            };
            if text.is_empty() {
                format!("系统错误码 {code}")
            } else {
                format!("{text}（错误码 {code}）")
            }
        }

        pub fn status() -> SmStatus {
            unsafe {
                let Some(service) = main_service() else {
                    return SmStatus::NotFound;
                };
                let raw: isize = msg_send![service, status];
                SmStatus::from_raw(raw)
            }
        }

        pub fn register() -> Result<(), String> {
            unsafe {
                let Some(service) = main_service() else {
                    return Err("系统未提供登录项服务".into());
                };
                let mut error: *mut AnyObject = std::ptr::null_mut();
                let ok: bool =
                    msg_send![service, registerAndReturnError: &mut error as *mut *mut AnyObject];
                if ok {
                    Ok(())
                } else {
                    Err(error_text(error))
                }
            }
        }

        pub fn unregister() -> Result<(), String> {
            unsafe {
                let Some(service) = main_service() else {
                    return Err("系统未提供登录项服务".into());
                };
                let mut error: *mut AnyObject = std::ptr::null_mut();
                let ok: bool =
                    msg_send![service, unregisterAndReturnError: &mut error as *mut *mut AnyObject];
                if ok {
                    Ok(())
                } else {
                    Err(error_text(error))
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use imp::{migrate, set, status};

#[cfg(all(test, target_os = "macos"))]
pub(crate) fn sm_available() -> bool {
    imp::sm_available()
}

#[cfg(test)]
mod tests {
    use super::parse_launchctl_pid;

    #[test]
    fn parses_pid_from_launchctl_print() {
        let sample = "\tgui/501/com.baosfeng.yilan.autostart = {\n\tactive count = 4\n\tstate = running\n\tpid = 88832\n\tprogram = /Applications/一览.app/Contents/MacOS/yilan-desktop\n}";
        assert_eq!(parse_launchctl_pid(sample), Some(88832));
        assert_eq!(parse_launchctl_pid("\tstate = waiting\n\truns = 1\n"), None);
        assert_eq!(parse_launchctl_pid(""), None);
    }
}
