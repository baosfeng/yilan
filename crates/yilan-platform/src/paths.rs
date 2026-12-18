//! 配置与数据文件路径：`<config_dir>/yilan/*`。
//!
//! 没有配置目录（无家目录 / 容器内）时返回 None，上层回落默认值或在内存里跑。

use std::path::PathBuf;

pub const APP_DIR: &str = "yilan";
pub const SETTINGS_FILE: &str = "settings.json";
pub const TRAFFIC_FILE: &str = "traffic.json";
pub const CLIPBOARD_DIR: &str = "clipboard";
pub const CLIPBOARD_DB: &str = "clipboard.db";
pub const CLIPBOARD_IMAGES: &str = "images";
/// 凭据加密用的密钥文件（32 字节随机，0600）。
pub const CREDENTIALS_KEY: &str = "credentials.key";
/// 口令锁屏的 verifier 文件（M16.4，0600）。
pub const CLIPBOARD_LOCK: &str = "clipboard-lock.json";
/// 自定义通知音效库：`<config_dir>/yilan/sounds`（契约 §2 第 62 行）。
pub const SOUNDS_DIR: &str = "sounds";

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

/// 数据目录（与配置分离）：`<data_dir>/yilan`。
pub fn data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join(APP_DIR))
}

/// 剪贴板数据库：`<config_dir>/yilan/clipboard.db`。
pub fn clipboard_db_path() -> Option<PathBuf> {
    app_file(CLIPBOARD_DB)
}

/// 剪贴板图片目录：`<data_dir>/yilan/clipboard/images`。
pub fn clipboard_images_dir() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join(CLIPBOARD_DIR).join(CLIPBOARD_IMAGES))
}

/// 凭据密钥：`<data_dir>/yilan/credentials.key`（契约写的是 Application Support，同目录）。
pub fn credentials_key_path() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join(CREDENTIALS_KEY))
}

/// 剪贴板口令锁屏的 verifier 文件（M16.4 · G9 阶段 A，0600）：`<config_dir>/yilan/clipboard-lock.json`。
pub fn clipboard_lock_path() -> Option<PathBuf> {
    app_file(CLIPBOARD_LOCK)
}

/// 自定义音效库目录：`<config_dir>/yilan/sounds`。
pub fn sounds_dir() -> Option<PathBuf> {
    app_file(SOUNDS_DIR)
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
        if let Some(path) = clipboard_db_path() {
            assert_app_file(&path, CLIPBOARD_DB);
        }
        if let Some(path) = sounds_dir() {
            assert_app_file(&path, SOUNDS_DIR);
        }
    }

    #[test]
    fn clipboard_images_land_under_yilan_clipboard() {
        if let Some(path) = clipboard_images_dir() {
            assert_eq!(path.file_name().unwrap(), CLIPBOARD_IMAGES);
            assert_eq!(path.parent().unwrap().file_name().unwrap(), CLIPBOARD_DIR);
            assert_eq!(
                path.parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .file_name()
                    .unwrap(),
                APP_DIR
            );
        }
        if let Some(path) = data_dir() {
            assert_eq!(path.file_name().unwrap(), APP_DIR);
        }
        if let Some(path) = credentials_key_path() {
            assert_app_file(&path, CREDENTIALS_KEY);
        }
    }
}
