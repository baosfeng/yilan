//! 原生路径选择（目录 / 文件）。
//!
//! macOS 用 `NSOpenPanel`；取消返回 `Ok(None)`（不当作错误、也不伪装成某个路径）。
//! 尚未实现的平台返回中文 `Err`，由命令层显式报给界面。

#[cfg(target_os = "macos")]
pub fn pick_directory(title: &str) -> Result<Option<String>, String> {
    run_panel(title, true, &[])
}

#[cfg(target_os = "macos")]
pub fn pick_file(title: &str, extensions: &[&str]) -> Result<Option<String>, String> {
    run_panel(title, false, extensions)
}

/// 当前线程是否 macOS 主线程（`NSOpenPanel` 只能在主线程运行）。
#[cfg(target_os = "macos")]
pub fn is_main_thread() -> bool {
    objc2_foundation::MainThreadMarker::new().is_some()
}

#[cfg(not(target_os = "macos"))]
pub fn is_main_thread() -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub fn pick_directory(_title: &str) -> Result<Option<String>, String> {
    Err("当前平台暂不支持系统目录选择".to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn pick_file(_title: &str, _extensions: &[&str]) -> Result<Option<String>, String> {
    Err("当前平台暂不支持系统文件选择".to_string())
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // allowedFileTypes 仍可用且不引入 UniformTypeIdentifiers 新依赖
fn run_panel(title: &str, directory: bool, extensions: &[&str]) -> Result<Option<String>, String> {
    use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::{MainThreadMarker, NSArray, NSString};

    // Tauri 同步命令在主线程执行；拿不到主线程标记就明确报错，不 panic。
    let mtm = MainThreadMarker::new().ok_or_else(|| "路径选择器必须在主线程调用".to_string())?;
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(!directory);
    panel.setCanChooseDirectories(directory);
    panel.setAllowsMultipleSelection(false);
    panel.setCanCreateDirectories(directory);
    let title_ns = NSString::from_str(title);
    panel.setTitle(Some(&title_ns));
    if !extensions.is_empty() {
        let types: Vec<_> = extensions
            .iter()
            .map(|extension| NSString::from_str(extension))
            .collect();
        let allowed = NSArray::from_retained_slice(&types);
        panel.setAllowedFileTypes(Some(&allowed));
    }
    if panel.runModal() != NSModalResponseOK {
        return Ok(None);
    }
    let url = panel
        .URL()
        .ok_or_else(|| "选择器没有返回路径".to_string())?;
    match url.path() {
        Some(path) => Ok(Some(path.to_string())),
        None => Err("无法读取所选路径".to_string()),
    }
}
