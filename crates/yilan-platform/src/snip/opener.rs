//! 打开文件 / 用指定 App 打开（M16.4 after-capture 快速动作）。
//!
//! App 名称 / bundle id 的输入校验在 `yilan-core::snip::after_capture::validate_open_with`；
//! 这里只做平台调用：`open` 一律以 argv 直传（不经 shell），并用 NSWorkspace 先确认 App 存在。

use std::path::Path;

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    use std::process::Command;

    /// 确认 App 存在并返回 `open` 的参数：bundle id → `-b`，App 名称 → `-a`。
    fn resolve_app(app: &str) -> Option<(&'static str, String)> {
        let workspace = NSWorkspace::sharedWorkspace();
        let name = NSString::from_str(app);
        if let Some(url) = workspace.URLForApplicationWithBundleIdentifier(&name) {
            if url
                .path()
                .is_some_and(|path| Path::new(&path.to_string()).exists())
            {
                return Some(("-b", app.to_string()));
            }
        }
        #[allow(deprecated)]
        let found = workspace.fullPathForApplication(&name);
        if found.is_some_and(|path| Path::new(&path.to_string()).exists()) {
            return Some(("-a", app.to_string()));
        }
        None
    }

    /// App 是否已安装（bundle id 或名称）。
    pub fn app_available(app: &str) -> bool {
        resolve_app(app).is_some()
    }

    /// 用默认程序打开文件。路径由命令层校验为存在的文件绝对路径，不会以 `-` 开头。
    pub fn open_file(path: &Path) -> Result<(), String> {
        let status = Command::new("/usr/bin/open")
            .arg(path)
            .status()
            .map_err(|error| format!("打开文件失败：{error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("打开文件失败（open 退出码 {:?}）", status.code()))
        }
    }

    /// 用指定 App 打开：先确认 App 存在（找不到 → 中文错误），再 `open -b/-a <app> <path>`。
    pub fn open_with_app(path: &Path, app: &str) -> Result<(), String> {
        let Some((flag, target)) = resolve_app(app) else {
            return Err(format!("找不到 App「{app}」，请检查 App 名称或 bundle id"));
        };
        let status = Command::new("/usr/bin/open")
            .arg(flag)
            .arg(&target)
            .arg(path)
            .status()
            .map_err(|error| format!("用「{app}」打开失败：{error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "用「{app}」打开失败（open 退出码 {:?}）",
                status.code()
            ))
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;

    pub fn app_available(_app: &str) -> bool {
        false
    }

    pub fn open_file(_path: &Path) -> Result<(), String> {
        Err("打开文件仅支持 macOS".to_string())
    }

    pub fn open_with_app(_path: &Path, _app: &str) -> Result<(), String> {
        Err("用指定 App 打开仅支持 macOS".to_string())
    }
}

/// App 是否已安装（bundle id 或名称）。
pub fn app_available(app: &str) -> bool {
    imp::app_available(app)
}

/// 用系统默认程序打开文件。
pub fn open_file(path: &Path) -> Result<(), String> {
    imp::open_file(path)
}

/// 用指定 App（bundle id 或名称）打开文件。
pub fn open_with_app(path: &Path, app: &str) -> Result<(), String> {
    imp::open_with_app(path, app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_app_is_not_available() {
        assert!(
            !app_available("com.yilan.definitely-not-a-real-app"),
            "不存在的 bundle id 应报告不可用"
        );
        assert!(
            !app_available("Yilan Definitely Not A Real App"),
            "不存在的 App 名称应报告不可用"
        );
    }

    #[test]
    fn missing_path_cannot_be_opened() {
        let missing = std::env::temp_dir().join("yilan-opener-not-exists.png");
        assert!(open_file(&missing).is_err());
        assert!(open_with_app(&missing, "Preview").is_err());
    }
}
