//! 配置路径：`<config_dir>/yilan/settings.json`。
//!
//! 没有配置目录（无家目录 / 容器内）时返回 None，上层回落默认设置。

use std::path::PathBuf;

pub const APP_DIR: &str = "yilan";
pub const SETTINGS_FILE: &str = "settings.json";

pub fn settings_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(APP_DIR).join(SETTINGS_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_path_ends_with_app_dir_and_file() {
        // 无家目录的环境（容器内）允许返回 None。
        if let Some(path) = settings_path() {
            assert_eq!(path.file_name().unwrap(), SETTINGS_FILE);
            assert_eq!(path.parent().unwrap().file_name().unwrap(), APP_DIR);
        }
    }
}
