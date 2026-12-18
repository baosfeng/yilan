//! M16.4：截图提交后的快速动作命令（打开文件 / 访达显示 / 复制路径 / 用配置 App 打开）。
//!
//! 只在提交成功后由覆盖层快速动作条调用：不写截图历史、不再复制图像、不再提交。
//! 纯逻辑（路径解析 / App 名解析 / 复制文本）可与 Tauri state 解耦，便于临时目录单测。

use std::path::PathBuf;
use std::sync::Arc;

use tauri::State;
use yilan_core::snip::after_capture::validate_open_with;
use yilan_platform::clipboard::ClipboardPort;

use super::SnipState;

/// 校验要操作的落盘文件：非空、存在、是普通文件。
pub fn commit_path(path: &str) -> Result<PathBuf, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("缺少截图文件路径".to_string());
    }
    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(format!("截图文件不存在：{trimmed}"));
    }
    if !path.is_file() {
        return Err("路径不是文件".to_string());
    }
    Ok(path)
}

/// 解析「用配置 App 打开」的目标：命令参数优先，否则读设置；空 = 未配置（中文错误）。
pub fn resolve_open_with(explicit: Option<&str>, configured: &str) -> Result<String, String> {
    let raw = explicit
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(configured);
    match validate_open_with(raw)? {
        Some(app) => Ok(app),
        None => Err(
            "尚未配置用于打开的 App，请先在「截图与贴图」设置中填写 App 名称或 bundle id"
                .to_string(),
        ),
    }
}

/// 复制路径文本到剪贴板（普通文本写入：会被剪贴板历史按既有规则采集为文本条目；不写截图历史）。
pub fn copy_path_with(port: &dyn ClipboardPort, path: &str) -> Result<(), String> {
    let text = path.trim();
    if text.is_empty() {
        return Err("缺少截图文件路径".to_string());
    }
    port.write_text(text)
        .map_err(|error| format!("复制路径失败：{error}"))
}

/// 用默认程序打开落盘的截图文件。
#[tauri::command]
pub fn snip_open_file(path: String) -> Result<(), String> {
    let path = commit_path(&path)?;
    yilan_platform::snip::opener::open_file(&path)
}

/// 在 Finder 中显示落盘的截图文件（复用已有 `open -R` reveal）。
#[tauri::command]
pub fn snip_reveal_path(path: String) -> Result<(), String> {
    let path = commit_path(&path)?;
    if crate::clipboard::backup::reveal(&path) {
        Ok(())
    } else {
        Err("在访达中显示失败：系统未响应或文件已不可用".to_string())
    }
}

/// 复制落盘截图的路径文本到剪贴板。
#[tauri::command]
pub fn snip_copy_path(state: State<'_, Arc<SnipState>>, path: String) -> Result<(), String> {
    copy_path_with(state.port.as_ref(), &path)
}

/// 用配置的 App 打开落盘截图；`app` 入参为空时读 `snip.afterCapture.openWith`。
#[tauri::command]
pub fn snip_open_with(path: String, app: Option<String>) -> Result<(), String> {
    let path = commit_path(&path)?;
    let snip = crate::settings::SettingsStore::new().current().snip;
    let app = resolve_open_with(app.as_deref(), &snip.after_capture.open_with)?;
    yilan_platform::snip::opener::open_with_app(&path, &app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    use yilan_platform::clipboard::{ClipboardRead, SourceApp};

    #[derive(Default)]
    struct RecordingPort {
        texts: Mutex<Vec<String>>,
    }

    impl ClipboardPort for RecordingPort {
        fn change_count(&self) -> Option<i64> {
            None
        }

        fn read(&self, _ignored_bundle_ids: &[String]) -> Result<ClipboardRead, String> {
            Err("测试端口不读取".to_string())
        }

        fn write_text(&self, text: &str) -> Result<(), String> {
            self.texts.lock().expect("测试锁").push(text.to_string());
            Ok(())
        }

        fn write_image(&self, _bytes: &[u8], _uti: &str) -> Result<(), String> {
            Ok(())
        }

        fn write_files(&self, _paths: &[PathBuf]) -> Result<(), String> {
            Ok(())
        }

        fn accessibility_trusted(&self) -> bool {
            false
        }

        fn synthesize_paste(&self) -> bool {
            false
        }

        fn frontmost(&self) -> Option<SourceApp> {
            None
        }

        fn activate(&self, _bundle_id: &str) -> bool {
            false
        }

        fn idle_seconds(&self) -> Option<f64> {
            None
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("yilan-quick-actions-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("建临时目录");
        directory
    }

    #[test]
    fn commit_path_requires_existing_regular_file() {
        let dir = temp_dir("path");
        let file = dir.join("shot.png");
        fs::write(&file, b"png").expect("写临时文件");
        assert_eq!(commit_path(&file.to_string_lossy()).unwrap(), file);
        assert!(commit_path("").is_err());
        assert!(commit_path(&dir.join("missing.png").to_string_lossy()).is_err());
        assert!(commit_path(&dir.to_string_lossy()).is_err(), "目录不是文件");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_path_writes_the_plain_text_without_touching_image_history() {
        let port = RecordingPort::default();
        copy_path_with(&port, "  /tmp/yilan-shot.png  ").expect("复制路径");
        assert_eq!(
            port.texts.lock().expect("测试锁").as_slice(),
            ["/tmp/yilan-shot.png".to_string()]
        );
        assert!(copy_path_with(&port, "   ").is_err());
        assert_eq!(
            port.texts.lock().expect("测试锁").len(),
            1,
            "空路径不写剪贴板"
        );
    }

    #[test]
    fn resolve_open_with_prefers_explicit_then_setting() {
        assert_eq!(
            resolve_open_with(Some("Preview"), "com.apple.Preview"),
            Ok("Preview".to_string())
        );
        assert_eq!(
            resolve_open_with(None, "com.apple.Preview"),
            Ok("com.apple.Preview".to_string())
        );
        assert_eq!(
            resolve_open_with(Some("  "), "Preview"),
            Ok("Preview".to_string())
        );
        let empty = resolve_open_with(None, "   ").expect_err("未配置应有中文错误");
        assert!(empty.contains("尚未配置"), "{empty}");
        let bad = resolve_open_with(Some("Preview; rm -rf ~"), "").expect_err("元字符应被拒绝");
        assert!(bad.contains("shell 元字符"), "{bad}");
        let path_like =
            resolve_open_with(None, "/Applications/Preview.app").expect_err("路径应被拒绝");
        assert!(path_like.contains("路径分隔符"), "{path_like}");
    }
}
