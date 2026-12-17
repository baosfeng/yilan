//! 截图历史存储（M11.5）：`<config_dir>/yilan/snips/` 下的 `history.json`、原图、缩略图、sidecar。
//!
//! 纯模型在 `yilan_core::snip::history`；这里只做文件读写 / 清理 / 缺失与损坏容忍。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::snip::history::{
    is_safe_relative, HistoryFile, SnipHistoryEntry, HISTORY_FILE, ORIGINALS_DIR, SIDECAR_DIR,
    THUMBS_DIR,
};
use yilan_platform::snip::compose::Bitmap;

pub const THUMB_MAX_SIDE: u32 = 240;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

/// `<config_dir>/yilan/snips/`。
pub fn store_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|directory| directory.join("yilan").join("snips"))
}

pub fn store() -> Option<HistoryStore> {
    static STORE: OnceLock<Option<HistoryStore>> = OnceLock::new();
    STORE
        .get_or_init(|| store_dir().map(HistoryStore::new))
        .clone()
}

/// 历史存储根；所有相对路径都相对它解析，绝不越出目录。
#[derive(Clone, Debug)]
pub struct HistoryStore {
    root: PathBuf,
}

impl HistoryStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn history_path(&self) -> PathBuf {
        self.root.join(HISTORY_FILE)
    }

    /// 相对路径 → 绝对路径；非法（绝对 / `..` / 空）返回 None。
    pub fn resolve(&self, relative: &str) -> Option<PathBuf> {
        if !is_safe_relative(relative) {
            return None;
        }
        Some(self.root.join(relative))
    }

    pub fn rel_original(id: &str) -> String {
        format!("{ORIGINALS_DIR}/{id}.png")
    }

    pub fn rel_thumbnail(id: &str) -> String {
        format!("{THUMBS_DIR}/{id}.png")
    }

    pub fn rel_sidecar(id: &str) -> String {
        format!("{SIDECAR_DIR}/{id}.json")
    }

    /// 读清单；缺失按空，损坏则改名备份 `history.json.corrupt-<ms>` 后按空继续（不覆盖坏文件）。
    pub fn load(&self) -> HistoryFile {
        match fs::read_to_string(self.history_path()) {
            Ok(text) => match HistoryFile::parse_json(&text) {
                Ok(file) => file,
                Err(_) => {
                    let backup = self
                        .history_path()
                        .with_file_name(format!("history.json.corrupt-{}", now_ms()));
                    let _ = fs::rename(self.history_path(), backup);
                    HistoryFile::new()
                }
            },
            Err(_) => HistoryFile::new(),
        }
    }

    pub fn save(&self, file: &HistoryFile) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|error| format!("创建历史目录失败：{error}"))?;
        let json = file.to_json_pretty()?;
        write_atomic(&self.history_path(), json.as_bytes())
    }

    pub fn write_asset(&self, relative: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self
            .resolve(relative)
            .ok_or_else(|| format!("历史资源路径非法：{relative}"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("创建历史资源目录失败：{error}"))?;
        }
        write_atomic(&path, bytes)
    }

    pub fn read_asset(&self, relative: &str) -> Option<Vec<u8>> {
        let path = self.resolve(relative)?;
        fs::read(path).ok()
    }

    fn remove_asset(&self, relative: &str) {
        if let Some(path) = self.resolve(relative) {
            let _ = fs::remove_file(path);
        }
    }

    /// 删除条目的 snips 内资产（原图 / 缩略图 / sidecar）；绝不删用户 `outputPath`。
    pub fn remove_assets(&self, entry: &SnipHistoryEntry) {
        for relative in [
            &entry.original_path,
            &entry.thumbnail_path,
            &entry.sidecar_path,
        ] {
            if !relative.is_empty() {
                self.remove_asset(relative);
            }
        }
    }

    /// 写入一条历史（含原图 / 缩略图 / sidecar）→ 超上限清理并删除被挤出资产。
    /// 历史写失败不应影响已完成的保存；调用方只记日志即可。
    pub fn push_with_assets(
        &self,
        entry: SnipHistoryEntry,
        original_png: &[u8],
        sidecar_json: &str,
        limit: usize,
    ) -> Result<HistoryFile, String> {
        let thumbnail = thumbnail_png(original_png, THUMB_MAX_SIDE);
        self.write_asset(&entry.original_path, original_png)?;
        self.write_asset(&entry.sidecar_path, sidecar_json.as_bytes())?;
        if let Some(bytes) = &thumbnail {
            self.write_asset(&entry.thumbnail_path, bytes)?;
        }
        let mut file = self.load();
        let evicted = file.push(entry, limit);
        self.save(&file)?;
        for old in &evicted {
            self.remove_assets(old);
        }
        Ok(file)
    }

    pub fn remove_entry(&self, id: &str) -> bool {
        let mut file = self.load();
        let Some(entry) = file.remove(id) else {
            return false;
        };
        let saved = self.save(&file).is_ok();
        self.remove_assets(&entry);
        saved
    }

    pub fn entry(&self, id: &str) -> Option<SnipHistoryEntry> {
        self.load().find(id).cloned()
    }
}

/// 原子写：同目录临时文件写完 rename。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "目标路径没有父目录".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("创建目录失败：{error}"))?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, bytes).map_err(|error| format!("写临时文件失败：{error}"))?;
    fs::rename(&tmp, path).map_err(|error| {
        let _ = fs::remove_file(&tmp);
        format!("替换文件失败：{error}")
    })
}

/// 缩略图：最长边 ≤ max_side 的 PNG；解码失败返回 None（列表容忍无缩略图）。
pub fn thumbnail_png(png: &[u8], max_side: u32) -> Option<Vec<u8>> {
    let bitmap = Bitmap::from_png(png).ok()?;
    let long = bitmap.width().max(bitmap.height());
    let resized = if long > max_side.max(1) {
        let factor = max_side as f64 / long as f64;
        bitmap.resized(
            ((bitmap.width() as f64 * factor).round() as u32).max(1),
            ((bitmap.height() as f64 * factor).round() as u32).max(1),
        )
    } else {
        bitmap
    };
    resized.to_png().ok()
}

/// 供同 crate 其它模块单测复用的夹具（仅测试编译）。
#[cfg(test)]
pub mod tests_support {
    use super::*;
    use yilan_core::snip::annotation::Rgba;
    use yilan_core::snip::history::RectJson;

    pub fn temp_store(tag: &str) -> HistoryStore {
        let dir =
            std::env::temp_dir().join(format!("yilan-snip-shared-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        HistoryStore::new(dir)
    }

    pub fn test_png(w: u32, h: u32) -> Vec<u8> {
        Bitmap::new(w, h, Rgba::new(10, 120, 200, 255))
            .to_png()
            .expect("png")
    }

    pub fn sample_entry(id: &str, created_at: i64, selection: RectJson) -> SnipHistoryEntry {
        SnipHistoryEntry {
            id: id.to_string(),
            created_at,
            width: 20.0,
            height: 15.0,
            pixel_width: 40,
            pixel_height: 30,
            original_path: HistoryStore::rel_original(id),
            output_path: format!("/tmp/output-{id}.png"),
            thumbnail_path: HistoryStore::rel_thumbnail(id),
            sidecar_path: HistoryStore::rel_sidecar(id),
            selection,
            crop: selection,
            scale: 2.0,
            display_id: 1,
            mode: "region".to_string(),
            format: "png".to_string(),
            preset: "none".to_string(),
            annotation_count: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::snip::annotation::Rgba;
    use yilan_core::snip::history::{AnnotationSidecar, RectJson, SIDECAR_VERSION};

    fn temp_store(tag: &str) -> HistoryStore {
        let dir =
            std::env::temp_dir().join(format!("yilan-snip-history-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        HistoryStore::new(dir)
    }

    fn png(w: u32, h: u32, color: Rgba) -> Vec<u8> {
        Bitmap::new(w, h, color).to_png().expect("png")
    }

    fn entry(id: &str, created_at: i64, _store: &HistoryStore) -> SnipHistoryEntry {
        SnipHistoryEntry {
            id: id.to_string(),
            created_at,
            width: 16.0,
            height: 12.0,
            pixel_width: 32,
            pixel_height: 24,
            original_path: HistoryStore::rel_original(id),
            output_path: format!("/tmp/output-{id}.png"),
            thumbnail_path: HistoryStore::rel_thumbnail(id),
            sidecar_path: HistoryStore::rel_sidecar(id),
            selection: RectJson {
                x: 0.0,
                y: 0.0,
                w: 16.0,
                h: 12.0,
            },
            crop: RectJson {
                x: 0.0,
                y: 0.0,
                w: 16.0,
                h: 12.0,
            },
            scale: 2.0,
            display_id: 1,
            mode: "region".to_string(),
            format: "png".to_string(),
            preset: "none".to_string(),
            annotation_count: 0,
        }
    }

    fn sidecar_json() -> String {
        AnnotationSidecar {
            version: SIDECAR_VERSION,
            annotations: vec![serde_json::json!({
                "id": 1, "kind": "rectangle",
                "start": { "x": 1.0, "y": 2.0 }, "end": { "x": 5.0, "y": 6.0 },
                "points": [], "text": "", "rotation": 0.0,
                "style": { "color": "#FF3B30", "lineWidth": 3.0 },
                "z": 1
            })],
            selection: RectJson {
                x: 0.0,
                y: 0.0,
                w: 16.0,
                h: 12.0,
            },
            crop: RectJson {
                x: 0.0,
                y: 0.0,
                w: 16.0,
                h: 12.0,
            },
            scale: 2.0,
        }
        .to_json_pretty()
        .expect("json")
    }

    #[test]
    fn push_writes_assets_json_and_thumbnail() {
        let store = temp_store("assets");
        let image = png(64, 48, Rgba::new(200, 10, 10, 255));
        let file = store
            .push_with_assets(entry("100-1", 100, &store), &image, &sidecar_json(), 20)
            .expect("push");
        assert_eq!(file.entries.len(), 1);
        assert_eq!(store.load(), file);
        assert_eq!(
            fs::read(store.resolve(&file.entries[0].original_path).unwrap()).unwrap(),
            image
        );
        assert!(store.read_asset(&file.entries[0].thumbnail_path).is_some());
        // 缩略图最长边 ≤ 240
        let thumb =
            Bitmap::from_png(&store.read_asset(&file.entries[0].thumbnail_path).unwrap()).unwrap();
        assert!(thumb.width().max(thumb.height()) <= THUMB_MAX_SIDE);
        // sidecar 往返
        let text =
            String::from_utf8(store.read_asset(&file.entries[0].sidecar_path).unwrap()).unwrap();
        let parsed = AnnotationSidecar::parse_json(&text).unwrap();
        assert_eq!(parsed.annotations.len(), 1);
        assert_eq!(
            parsed.annotations[0]["kind"],
            serde_json::json!("rectangle")
        );
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn limit_twenty_evicts_and_deletes_assets() {
        let store = temp_store("limit");
        let image = png(8, 8, Rgba::new(0, 0, 255, 255));
        for index in 0..25 {
            let id = format!("{index}-1");
            store
                .push_with_assets(
                    entry(&id, index as i64, &store),
                    &image,
                    &sidecar_json(),
                    20,
                )
                .expect("push");
        }
        let file = store.load();
        assert_eq!(file.entries.len(), 20);
        // 最旧的 5 条（0..4）被挤出，其资产被删
        for index in 0..5 {
            let id = format!("{index}-1");
            assert!(file.find(&id).is_none(), "{id} 应被挤出");
            assert!(!store
                .resolve(&HistoryStore::rel_original(&id))
                .unwrap()
                .exists());
            assert!(!store
                .resolve(&HistoryStore::rel_sidecar(&id))
                .unwrap()
                .exists());
        }
        assert!(file.find("24-1").is_some());
        assert_eq!(file.entries[0].id, "24-1");
        // 被挤出的历史不删除用户 outputPath（本测试未创建，不存在的断言无意义，检查不报错即可）
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn corrupt_history_is_backed_up_and_missing_files_tolerated() {
        let store = temp_store("corrupt");
        fs::create_dir_all(store.root()).unwrap();
        fs::write(store.history_path(), "{not json").unwrap();
        let file = store.load();
        assert!(file.entries.is_empty());
        let backups: Vec<_> = fs::read_dir(store.root())
            .unwrap()
            .filter_map(|item| item.ok())
            .filter(|item| {
                item.file_name()
                    .to_string_lossy()
                    .starts_with("history.json.corrupt-")
            })
            .collect();
        assert_eq!(backups.len(), 1, "坏清单应被备份");
        // 正常清单 + 文件缺失：条目保留，读取资产返回 None，不报错
        let image = png(8, 8, Rgba::new(0, 0, 0, 255));
        store
            .push_with_assets(entry("2-1", 2, &store), &image, &sidecar_json(), 20)
            .expect("push");
        fs::remove_file(
            store
                .resolve(&store.load().entries[0].original_path)
                .unwrap(),
        )
        .unwrap();
        let loaded = store.load();
        assert_eq!(loaded.entries.len(), 1);
        assert!(store.read_asset(&loaded.entries[0].original_path).is_none());
        // 删除缺失资产的条目也不失败
        assert!(store.remove_entry("2-1"));
        assert!(store.load().entries.is_empty());
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn remove_entry_keeps_output_and_rejects_unsafe_paths() {
        let store = temp_store("remove");
        let image = png(8, 8, Rgba::new(0, 0, 0, 255));
        store
            .push_with_assets(entry("9-1", 9, &store), &image, &sidecar_json(), 20)
            .expect("push");
        let output =
            std::env::temp_dir().join(format!("yilan-history-output-{}.png", std::process::id()));
        fs::write(&output, b"keep").unwrap();
        let mut file = store.load();
        file.entries[0].output_path = output.to_string_lossy().into_owned();
        store.save(&file).unwrap();
        assert!(store.remove_entry("9-1"));
        assert!(output.exists(), "删除历史不得删除用户成品");
        assert!(!store.remove_entry("9-1"));
        assert_eq!(store.resolve("../escape"), None);
        assert_eq!(store.resolve("/abs"), None);
        let _ = fs::remove_file(&output);
        let _ = fs::remove_dir_all(store.root());
    }
}
