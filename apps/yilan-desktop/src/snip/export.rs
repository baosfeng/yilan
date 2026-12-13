//! 截图出口：快速保存目录、命名与剪贴板（标注合成下一轮做）。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::snip::{naming, SnipFormat};

/// 快速保存目录（契约 §1.8，键 `snip.quickSaveDirectoryPath` 的默认值）。
pub const QUICK_SAVE_FOLDER: &str = "NetworkMonitor Snips";
/// 剪贴板图片 UTI。
pub const PNG_UTI: &str = "public.png";

/// `~/Pictures/NetworkMonitor Snips/`；取不到用户目录返回 None（上层显示「—」）。
pub fn quick_save_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Pictures").join(QUICK_SAVE_FOLDER))
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

/// 落盘：目录不存在就建，同秒重名加序号，返回最终路径。
pub fn save_png(dir: &Path, ms: i64, png: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|error| format!("创建截图目录失败：{error}"))?;
    let base = naming::file_name(ms, SnipFormat::Png);
    let name = naming::unique_file_name_with(&base, |candidate| dir.join(candidate).exists());
    let path = dir.join(name);
    fs::write(&path, png).map_err(|error| format!("写截图文件失败：{error}"))?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("yilan-snip-test-{tag}-{pid}"));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn quick_save_dir_points_at_pictures() {
        let dir = quick_save_dir().expect("有用户目录");
        assert!(dir.ends_with(QUICK_SAVE_FOLDER));
        assert!(dir.to_string_lossy().contains("Pictures"));
    }

    #[test]
    fn save_png_names_with_snipaste_prefix_and_dedupes() {
        let dir = temp_dir("save");
        let first = save_png(&dir, 1_704_135_845_000, b"png-1").expect("写第一张");
        assert_eq!(
            first.file_name().and_then(|name| name.to_str()),
            Some("Snipaste_2024-01-02_03-04-05.png")
        );
        assert_eq!(fs::read(&first).unwrap(), b"png-1");
        let second = save_png(&dir, 1_704_135_845_000, b"png-2").expect("写第二张");
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("Snipaste_2024-01-02_03-04-05_2.png")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
