//! 剪贴板条目的自定义显示名（⌘R 重命名）：M21 弹出条原型需要，core 模型暂无 name 字段。
//!
//! 以 `<data_dir>/yilan/clipboard-names.json` 侧车保存（id → 名称，最多 40 字）；
//! 不改冻结的 ClipItem 契约，前端按 id 合并名称并参与搜索匹配。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const NAME_MAX_CHARS: usize = 40;

pub fn names_path() -> Option<PathBuf> {
    yilan_platform::paths::clipboard_db_path()
        .and_then(|path| path.parent().map(|dir| dir.join("clipboard-names.json")))
}

pub fn read_names(path: &Path) -> HashMap<String, String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<HashMap<String, String>>(&text).ok())
        .unwrap_or_default()
}

pub fn write_names(path: &Path, names: &HashMap<String, String>) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| format!("创建配置目录失败：{error}"))?;
    }
    let json = serde_json::to_string_pretty(names)
        .map_err(|error| format!("序列化名称表失败：{error}"))?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, json).map_err(|error| format!("写入名称表失败：{error}"))?;
    fs::rename(&temp, path).map_err(|error| format!("替换名称表失败：{error}"))
}

/// 规范化名称：去首尾空白、最多 40 字；空串表示清除自定义名称。
pub fn normalize_name(raw: &str) -> String {
    raw.trim()
        .chars()
        .take(NAME_MAX_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

#[tauri::command]
pub fn clipboard_names() -> HashMap<String, String> {
    names_path()
        .map(|path| read_names(&path))
        .unwrap_or_default()
}

#[tauri::command]
pub fn clipboard_set_name(id: String, name: String) -> Result<HashMap<String, String>, String> {
    let path = names_path().ok_or_else(|| "找不到配置目录".to_string())?;
    let mut names = read_names(&path);
    let name = normalize_name(&name);
    if name.is_empty() {
        names.remove(&id);
    } else {
        names.insert(id, name);
    }
    write_names(&path, &names)?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_and_limits_chars() {
        assert_eq!(normalize_name("  发布说明  "), "发布说明");
        assert_eq!(
            normalize_name(&"字".repeat(60)).chars().count(),
            NAME_MAX_CHARS
        );
        assert_eq!(normalize_name("   "), "");
    }

    #[test]
    fn names_round_trip_through_file() {
        let dir = std::env::temp_dir().join(format!("yilan-names-test-{}", std::process::id()));
        let path = dir.join("clipboard-names.json");
        let mut names = HashMap::new();
        names.insert("clip-1".to_string(), "发布记录".to_string());
        write_names(&path, &names).expect("write names");
        assert_eq!(
            read_names(&path).get("clip-1").map(String::as_str),
            Some("发布记录")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
