//! 配置与数据文件路径：`<config_dir>/yilan/*`。
//!
//! 没有配置目录（无家目录 / 容器内）时返回 None，上层回落默认值或在内存里跑。

use std::path::PathBuf;

pub const APP_DIR: &str = "yilan";
pub const SETTINGS_FILE: &str = "settings.json";
pub const TRAFFIC_FILE: &str = "traffic.json";

fn app_file(name: &str) -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(APP_DIR).join(name))
}

/// 设置文件：菜单栏指标配置。
pub fn settings_path() -> Option<PathBuf> {
    app_file(SETTINGS_FILE)
}

/// 当日流量基线文件。
pub fn traffic_path() -> Option<PathBuf> {
    app_file(TRAFFIC_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_app_file(path: &std::path::Path, file: &str) {
        assert_eq!(path.file_name().unwrap(), file);
        assert_eq!(path.parent().unwrap().file_name().unwrap(), APP_DIR);
    }

    #[test]
    fn paths_land_under_app_dir() {
        // 无家目录的环境（容器内）允许返回 None。
        if let Some(path) = settings_path() {
            assert_app_file(&path, SETTINGS_FILE);
        }
        if let Some(path) = traffic_path() {
            assert_app_file(&path, TRAFFIC_FILE);
        }
    }
}
