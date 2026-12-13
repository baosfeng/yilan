//! 设置读写：`<config_dir>/yilan/settings.json`。
//!
//! 读不到、解析失败、字段缺失一律回落默认值；写失败把错误交给调用方，都不 panic。

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::clipboard::ClipSettings;
use crate::menubar::MenubarConfig;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Settings {
    #[serde(default)]
    pub menubar: MenubarConfig,
    /// 剪贴板设置段；缺失时用默认值，不影响既有的 menubar 段。
    #[serde(default)]
    pub clipboard: ClipSettings,
}

impl Settings {
    /// 从文件加载；文件缺失或内容损坏时返回默认设置。
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// 没有配置目录时（无家目录等）同样回落默认。
    pub fn load_or_default(path: Option<&Path>) -> Self {
        path.map(Self::load).unwrap_or_default()
    }

    /// 写入（自动建父目录）；失败由调用方决定怎么提示。
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menubar::MetricId;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("yilan-settings-{tag}-{nanos}"))
            .join("settings.json")
    }

    #[test]
    fn save_then_load_round_trips() {
        let path = temp_path("round-trip");
        let settings = Settings {
            menubar: MenubarConfig {
                enabled: vec![MetricId::Cpu, MetricId::TodayTotal],
                unit_compact: false,
            },
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn broken_or_missing_config_falls_back_to_default() {
        let missing = temp_path("missing");
        assert_eq!(Settings::load(&missing), Settings::default());
        assert_eq!(Settings::load_or_default(None), Settings::default());

        let broken = temp_path("broken");
        fs::create_dir_all(broken.parent().unwrap()).unwrap();
        fs::write(&broken, "{ not json").unwrap();
        assert_eq!(Settings::load(&broken), Settings::default());
        let _ = fs::remove_dir_all(broken.parent().unwrap());
    }

    #[test]
    fn contract_defaults_survive_disk() {
        let path = temp_path("defaults");
        Settings::default().save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"downlink\"") && text.contains("\"unitCompact\""));
        assert_eq!(Settings::load(&path), Settings::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
