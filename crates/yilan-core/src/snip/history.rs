//! 截图历史纯模型（M11.5）：条目、清单、annotation sidecar、重开时坐标回填。
//!
//! 零 IO：文件读写、缩略图与上限清理的文件删除在 desktop `snip/history_store.rs`。
//! 字段冻结见 `docs/23-M11.5-M14.3契约.md` §1.3。

use serde::{Deserialize, Serialize};

use crate::snip::geometry::Rect;

pub const HISTORY_VERSION: u32 = 1;
pub const HISTORY_LIMIT_MAX: u32 = 20;
pub const HISTORY_FILE: &str = "history.json";
pub const ORIGINALS_DIR: &str = "originals";
pub const SIDECAR_DIR: &str = "annotations";
pub const THUMBS_DIR: &str = "thumbs";
pub const SIDECAR_VERSION: u32 = 1;

/// 与覆盖层 `Rect` 同构的 JSON 矩形（x/y/w/h）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RectJson {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl From<Rect> for RectJson {
    fn from(value: Rect) -> Self {
        Self {
            x: value.x,
            y: value.y,
            w: value.w,
            h: value.h,
        }
    }
}

impl From<RectJson> for Rect {
    fn from(value: RectJson) -> Self {
        Rect::new(value.x, value.y, value.w, value.h)
    }
}

/// 一条历史：成品路径 + 原图/缩略图/标注 sidecar 的相对路径。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SnipHistoryEntry {
    pub id: String,
    pub created_at: i64,
    /// 逻辑点尺寸（选区/原图 ÷ scale）。
    pub width: f64,
    pub height: f64,
    /// 成品像素尺寸。
    pub pixel_width: u32,
    pub pixel_height: u32,
    /// 相对 `snips/` 的路径：无标注原图 / 缩略图 / sidecar。
    pub original_path: String,
    pub output_path: String,
    pub thumbnail_path: String,
    pub sidecar_path: String,
    /// 原始选区（屏本地点，左上原点）。
    pub selection: RectJson,
    /// 原图（裁切后）在选区坐标系里的矩形。
    pub crop: RectJson,
    pub scale: f64,
    pub display_id: u32,
    /// region / window / fullScreen / scroll / historyEdit。
    pub mode: String,
    pub format: String,
    pub preset: String,
    pub annotation_count: usize,
}

impl Default for SnipHistoryEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            created_at: 0,
            width: 0.0,
            height: 0.0,
            pixel_width: 0,
            pixel_height: 0,
            original_path: String::new(),
            output_path: String::new(),
            thumbnail_path: String::new(),
            sidecar_path: String::new(),
            selection: RectJson::default(),
            crop: RectJson::default(),
            scale: 1.0,
            display_id: 0,
            mode: String::new(),
            format: "png".to_string(),
            preset: "none".to_string(),
            annotation_count: 0,
        }
    }
}

/// 仅接受普通相对路径（拒绝绝对路径、`..`、空串）。
pub fn is_safe_relative(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.contains('\\') {
        return false;
    }
    let normalized = trimmed.strip_prefix("./").unwrap_or(trimmed);
    !normalized.is_empty()
        && normalized
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// 历史清单（`history.json`）；最新在前。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryFile {
    pub version: u32,
    pub entries: Vec<SnipHistoryEntry>,
}

impl Default for HistoryFile {
    fn default() -> Self {
        Self {
            version: HISTORY_VERSION,
            entries: Vec::new(),
        }
    }
}

impl HistoryFile {
    pub fn new() -> Self {
        Self::default()
    }

    /// 解析；容忍空文件（按空清单）与版本缺省；结构不符报错（调用方不覆盖坏文件）。
    pub fn parse_json(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Ok(Self::new());
        }
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|error| format!("历史清单 JSON 损坏：{error}"))?;
        if !value.is_object() {
            return Err("历史清单不是对象".to_string());
        }
        let mut parsed: HistoryFile =
            serde_json::from_value(value).map_err(|error| format!("历史清单字段不符：{error}"))?;
        parsed.version = HISTORY_VERSION;
        parsed.entries.retain(|entry| {
            !entry.id.trim().is_empty()
                && (entry.original_path.is_empty() || is_safe_relative(&entry.original_path))
                && (entry.thumbnail_path.is_empty() || is_safe_relative(&entry.thumbnail_path))
                && (entry.sidecar_path.is_empty() || is_safe_relative(&entry.sidecar_path))
        });
        Ok(parsed)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|error| format!("序列化历史清单失败：{error}"))
    }

    pub fn find(&self, id: &str) -> Option<&SnipHistoryEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// 同毫秒序号：`<ms>-1`、`<ms>-2`…；已存在则递增。
    pub fn next_id(&self, created_at: i64, taken: &[String]) -> String {
        let mut index: u32 = 1;
        loop {
            let candidate = format!("{created_at}-{index}");
            let used = self.entries.iter().any(|entry| entry.id == candidate)
                || taken.iter().any(|id| id == &candidate);
            if !used {
                return candidate;
            }
            index = index.saturating_add(1);
        }
    }

    /// 插入到最前并按 createdAt 降序（同时间保持插入序），保留前 `limit` 条；返回被挤出的条目。
    pub fn push(&mut self, entry: SnipHistoryEntry, limit: usize) -> Vec<SnipHistoryEntry> {
        let limit = limit.clamp(1, HISTORY_LIMIT_MAX as usize);
        self.entries.insert(0, entry);
        self.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.created_at));
        if self.entries.len() <= limit {
            return Vec::new();
        }
        self.entries.split_off(limit)
    }

    /// 删除指定 id，返回被删条目。
    pub fn remove(&mut self, id: &str) -> Option<SnipHistoryEntry> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.entries.remove(index))
    }
}

/// annotation sidecar：`annotations/<id>.json`。`annotations` 保持覆盖层 Annotation 的原始 JSON 形状。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AnnotationSidecar {
    pub version: u32,
    pub annotations: Vec<serde_json::Value>,
    pub selection: RectJson,
    pub crop: RectJson,
    pub scale: f64,
}

impl Default for AnnotationSidecar {
    fn default() -> Self {
        Self {
            version: SIDECAR_VERSION,
            annotations: Vec::new(),
            selection: RectJson::default(),
            crop: RectJson::default(),
            scale: 1.0,
        }
    }
}

impl AnnotationSidecar {
    pub fn parse_json(text: &str) -> Result<Self, String> {
        let mut parsed: Self =
            serde_json::from_str(text).map_err(|error| format!("标注 sidecar 损坏：{error}"))?;
        parsed.version = SIDECAR_VERSION;
        if !parsed.annotations.iter().all(|item| item.is_object()) {
            return Err("标注 sidecar 含非对象条目".to_string());
        }
        Ok(parsed)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|error| format!("序列化标注 sidecar 失败：{error}"))
    }

    /// 整体平移所有标注坐标（重开时把屏坐标换成原图坐标系）。
    pub fn rebased(&self, dx: f64, dy: f64) -> Self {
        let mut next = self.clone();
        for item in &mut next.annotations {
            rebase_annotation(item, dx, dy);
        }
        if let Some(selection) = next.selection.shift(dx, dy) {
            next.selection = selection;
        }
        next
    }
}

impl RectJson {
    pub fn shifted(&self, dx: f64, dy: f64) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: self.w,
            h: self.h,
        }
    }

    /// 仅当结果有限时平移。
    fn shift(&self, dx: f64, dy: f64) -> Option<Self> {
        let next = self.shifted(dx, dy);
        if next.x.is_finite() && next.y.is_finite() {
            Some(next)
        } else {
            None
        }
    }

    pub fn valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.w.is_finite()
            && self.h.is_finite()
            && self.w > 0.0
            && self.h > 0.0
    }
}

fn shift_point(value: &mut serde_json::Value, dx: f64, dy: f64) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let x = object.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let y = object.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
    object.insert("x".to_string(), serde_json::json!(x + dx));
    object.insert("y".to_string(), serde_json::json!(y + dy));
}

/// 平移单条标注 JSON 的 `start` / `end` / `points[]`。
pub fn rebase_annotation(item: &mut serde_json::Value, dx: f64, dy: f64) {
    let Some(object) = item.as_object_mut() else {
        return;
    };
    for key in ["start", "end"] {
        if let Some(point) = object.get_mut(key) {
            shift_point(point, dx, dy);
        }
    }
    if let Some(points) = object
        .get_mut("points")
        .and_then(|value| value.as_array_mut())
    {
        for point in points {
            shift_point(point, dx, dy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, created_at: i64) -> SnipHistoryEntry {
        SnipHistoryEntry {
            id: id.to_string(),
            created_at,
            original_path: format!("{ORIGINALS_DIR}/{id}.png"),
            output_path: format!("/tmp/{id}.png"),
            thumbnail_path: format!("{THUMBS_DIR}/{id}.png"),
            sidecar_path: format!("{SIDECAR_DIR}/{id}.json"),
            ..SnipHistoryEntry::default()
        }
    }

    #[test]
    fn push_keeps_latest_and_returns_evicted_beyond_twenty() {
        let mut file = HistoryFile::new();
        let mut evicted = Vec::new();
        for index in 0..25 {
            let id = format!("id-{index}");
            let removed = file.push(entry(&id, 1_000 + index), 20);
            evicted.extend(removed);
        }
        assert_eq!(file.entries.len(), 20);
        assert_eq!(file.entries[0].id, "id-24");
        assert_eq!(file.entries[19].id, "id-5");
        assert_eq!(evicted.len(), 5);
        assert!(evicted.iter().any(|item| item.id == "id-0"));
        // 上限硬顶 20（即使传入更大 limit）
        let mut capped = HistoryFile::new();
        for index in 0..25 {
            capped.push(entry(&format!("c-{index}"), index as i64), 999);
        }
        assert_eq!(capped.entries.len(), 20);
    }

    #[test]
    fn history_json_round_trip_and_tolerance() {
        let mut file = HistoryFile::new();
        let mut sample = entry("1704135845000-1", 1_704_135_845_000);
        sample.width = 320.0;
        sample.height = 240.0;
        sample.pixel_width = 640;
        sample.pixel_height = 480;
        sample.selection = RectJson {
            x: 10.0,
            y: 20.0,
            w: 320.0,
            h: 240.0,
        };
        sample.scale = 2.0;
        sample.mode = "region".to_string();
        sample.annotation_count = 2;
        file.push(sample.clone(), 20);
        let json = file.to_json_pretty().unwrap();
        assert_eq!(HistoryFile::parse_json(&json).unwrap(), file);
        // 空文件按空清单；坏 JSON 报错；非法相对路径条目被过滤
        assert_eq!(HistoryFile::parse_json("").unwrap().entries.len(), 0);
        assert!(HistoryFile::parse_json("{not json").is_err());
        let dirty = serde_json::json!({
            "version": 99,
            "entries": [
                { "id": "ok", "createdAt": 1, "originalPath": "originals/ok.png" },
                { "id": "bad", "createdAt": 2, "originalPath": "../escape.png" },
                { "id": "", "createdAt": 3 }
            ]
        })
        .to_string();
        let parsed = HistoryFile::parse_json(&dirty).unwrap();
        assert_eq!(parsed.version, HISTORY_VERSION);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].id, "ok");
    }

    #[test]
    fn next_id_increments_within_same_millisecond() {
        let mut file = HistoryFile::new();
        let id = file.next_id(1000, &[]);
        assert_eq!(id, "1000-1");
        file.push(entry(&id, 1000), 20);
        assert_eq!(file.next_id(1000, &[]), "1000-2");
        assert_eq!(file.next_id(1000, &["1000-2".to_string()]), "1000-3");
        assert_eq!(file.next_id(1001, &[]), "1001-1");
    }

    #[test]
    fn remove_and_find_by_id() {
        let mut file = HistoryFile::new();
        file.push(entry("a", 1), 20);
        file.push(entry("b", 2), 20);
        assert!(file.find("b").is_some());
        assert_eq!(file.remove("b").unwrap().id, "b");
        assert!(file.remove("b").is_none());
        assert_eq!(file.entries.len(), 1);
    }

    #[test]
    fn sidecar_round_trip_and_rebase_preserve_geometry() {
        let sidecar = AnnotationSidecar {
            version: SIDECAR_VERSION,
            annotations: vec![
                serde_json::json!({
                    "id": 1,
                    "kind": "rectangle",
                    "start": { "x": 110.0, "y": 120.0 },
                    "end": { "x": 210.0, "y": 160.0 },
                    "points": [{ "x": 110.0, "y": 120.0 }],
                    "text": "",
                    "rotation": 0.0,
                    "style": { "color": "#FF3B30", "lineWidth": 3.0, "filled": false, "dashed": false, "fontSize": 14.0, "bold": false, "block": 12.0, "blurRadius": 8.0, "feather": 24.0, "opacity": 0.3 },
                    "z": 1
                }),
                serde_json::json!({
                    "id": 2,
                    "kind": "freehand",
                    "start": { "x": 130.0, "y": 140.0 },
                    "end": { "x": 150.0, "y": 150.0 },
                    "points": [{ "x": 130.0, "y": 140.0 }, { "x": 150.0, "y": 150.0 }],
                    "text": "",
                    "rotation": 0.0,
                    "style": {},
                    "z": 2
                }),
            ],
            selection: RectJson {
                x: 100.0,
                y: 100.0,
                w: 300.0,
                h: 200.0,
            },
            crop: RectJson {
                x: 100.0,
                y: 100.0,
                w: 300.0,
                h: 200.0,
            },
            scale: 2.0,
        };
        let json = sidecar.to_json_pretty().unwrap();
        assert_eq!(AnnotationSidecar::parse_json(&json).unwrap(), sidecar);
        let rebased = sidecar.rebased(-100.0, -100.0);
        // 起点/终点/折线点都平移；id / style 原样保留
        assert_eq!(
            rebased.annotations[0]["start"]["x"],
            serde_json::json!(10.0)
        );
        assert_eq!(rebased.annotations[0]["end"]["y"], serde_json::json!(60.0));
        assert_eq!(
            rebased.annotations[0]["style"]["color"],
            serde_json::json!("#FF3B30")
        );
        assert_eq!(
            rebased.annotations[1]["points"][1]["x"],
            serde_json::json!(50.0)
        );
        assert_eq!(rebased.selection.x, 0.0);
        // 再平移回去恢复原值（往返）
        assert_eq!(rebased.rebased(100.0, 100.0), sidecar);
        // 反序列化：sidecar 缺字段走默认；非对象标注报错
        assert!(AnnotationSidecar::parse_json("{}")
            .unwrap()
            .annotations
            .is_empty());
        assert!(AnnotationSidecar::parse_json("{\"annotations\":[1]}").is_err());
    }

    #[test]
    fn safe_relative_paths_reject_traversal() {
        assert!(is_safe_relative("originals/a.png"));
        assert!(!is_safe_relative("/etc/passwd"));
        assert!(!is_safe_relative("../x.png"));
        assert!(!is_safe_relative("a/../b"));
        assert!(!is_safe_relative(""));
        assert!(!is_safe_relative("a\\b"));
        assert!(RectJson::from(Rect::new(1.0, 2.0, 3.0, 4.0)).valid());
    }
}
