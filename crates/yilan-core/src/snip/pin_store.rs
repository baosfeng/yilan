//! 贴图窗持久化清单（`<config_dir>/yilan/pins.json`）与重启恢复口径。
//!
//! 纯数据与校验：文件读写 / PNG 落盘在桌面层 `snip::pin_store`。清单只存"还在屏上"的
//! 贴图；关闭 / 销毁的贴图从清单移除并由桌面层删图（恢复池只在内存，不跨重启）。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::snip::geometry::Rect;
use crate::snip::pin::{clamp_alpha, clamp_pin_scale, PinRegistry, PinState};
use crate::snip::pin_content::PinContent;

/// 清单文件名（与 `settings.json` 同目录：`<config_dir>/yilan/`）。
pub const PIN_MANIFEST_FILE: &str = "pins.json";
/// 贴图图片目录（相对 yilan 配置目录）。
pub const PIN_IMAGE_DIR: &str = "pins";
/// 清单结构版本。
pub const PIN_MANIFEST_VERSION: u32 = 1;

fn one() -> f64 {
    1.0
}

/// 一张贴图的持久化记录：位置 / 尺寸 / 缩放 / 透明度 / 旋转 / 图片路径 + 分组与穿透态。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinRecord {
    pub id: u64,
    /// 相对 yilan 配置目录的图片路径（`pins/pin-<id>.png`）。
    pub image: String,
    /// 内容来源类型；旧清单缺省为 Image，Image 写回时省略字段。
    #[serde(default, skip_serializing_if = "PinContent::is_image")]
    pub content: PinContent,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default = "one")]
    pub alpha: f64,
    #[serde(default)]
    pub rotated: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub click_through: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_text: Option<String>,
}

impl PinRecord {
    /// 数值合法性：尺寸 > 0、坐标有限；不做钳制（钳制在 [`PinManifest::sanitize`]）。
    pub fn is_valid(&self) -> bool {
        self.w.is_finite()
            && self.h.is_finite()
            && self.w > 0.0
            && self.h > 0.0
            && self.x.is_finite()
            && self.y.is_finite()
            && self.scale.is_finite()
            && self.scale > 0.0
            && self.alpha.is_finite()
            && self.alpha > 0.0
            && !self.image.trim().is_empty()
    }

    fn normalized(mut self) -> Option<Self> {
        if !self.is_valid() {
            return None;
        }
        self.scale = clamp_pin_scale(self.scale);
        self.alpha = clamp_alpha(self.alpha);
        self.rotated %= 4;
        self.group = self
            .group
            .map(|group| group.trim().to_string())
            .filter(|group| !group.is_empty());
        Some(self)
    }

    /// 清单记录 → 内存状态（`image_key` 固定为 `pin-<id>`）。
    pub fn to_state(&self) -> Option<PinState> {
        let record = self.clone().normalized()?;
        let mut state = PinState::new(record.id, format!("pin-{}", record.id), rect_of(&record));
        state.scale = record.scale;
        state.alpha = record.alpha;
        state.rotated = record.rotated;
        state.group = record.group;
        state.click_through = record.click_through;
        state.source_text = record.source_text;
        state.content = record.content;
        Some(state)
    }
}

fn rect_of(record: &PinRecord) -> Rect {
    Rect::new(record.x, record.y, record.w, record.h)
}

/// 贴图清单：`pins`（在屏）+ `hidden_groups`（分组显隐态）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinManifest {
    pub version: u32,
    #[serde(default)]
    pub pins: Vec<PinRecord>,
    #[serde(default)]
    pub hidden_groups: Vec<String>,
}

impl Default for PinManifest {
    fn default() -> Self {
        Self {
            version: PIN_MANIFEST_VERSION,
            pins: Vec::new(),
            hidden_groups: Vec::new(),
        }
    }
}

impl PinManifest {
    pub fn new() -> Self {
        Self::default()
    }

    /// 解析 + 版本校验（损坏 / 版本不符都报错，不静默清空用户清单）。
    pub fn parse_json(text: &str) -> Result<Self, String> {
        let manifest: Self =
            serde_json::from_str(text).map_err(|error| format!("贴图清单解析失败：{error}"))?;
        if manifest.version != PIN_MANIFEST_VERSION {
            return Err(format!(
                "不支持的贴图清单版本 {}（当前 {PIN_MANIFEST_VERSION}）",
                manifest.version
            ));
        }
        Ok(manifest)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|error| format!("贴图清单序列化失败：{error}"))
    }

    pub fn find(&self, id: u64) -> Option<&PinRecord> {
        self.pins.iter().find(|record| record.id == id)
    }

    pub fn upsert(&mut self, record: PinRecord) {
        match self.pins.iter_mut().find(|item| item.id == record.id) {
            Some(slot) => *slot = record,
            None => self.pins.push(record),
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<PinRecord> {
        let index = self.pins.iter().position(|record| record.id == id)?;
        Some(self.pins.remove(index))
    }

    pub fn set_group_hidden(&mut self, group: &str, hidden: bool) {
        let group = group.trim();
        if group.is_empty() {
            return;
        }
        if hidden {
            if !self.hidden_groups.iter().any(|item| item == group) {
                self.hidden_groups.push(group.to_string());
            }
        } else {
            self.hidden_groups.retain(|item| item != group);
        }
    }

    /// 过滤坏记录 / 重复 id / 图片不存在的记录，钳制数值；返回被丢弃的 id。
    pub fn sanitize(&mut self, image_exists: impl Fn(&str) -> bool) -> Vec<u64> {
        let mut dropped = Vec::new();
        let mut seen = HashSet::new();
        let mut kept = Vec::with_capacity(self.pins.len());
        for record in self.pins.drain(..) {
            let Some(normalized) = record.clone().normalized() else {
                dropped.push(record.id);
                continue;
            };
            if !seen.insert(normalized.id) || !image_exists(&normalized.image) {
                dropped.push(record.id);
                continue;
            }
            kept.push(normalized);
        }
        self.pins = kept;
        let mut seen_groups = HashSet::new();
        self.hidden_groups = self
            .hidden_groups
            .iter()
            .map(|group| group.trim().to_string())
            .filter(|group| !group.is_empty() && seen_groups.insert(group.clone()))
            .collect();
        dropped
    }

    /// 内存注册表 → 清单（`image_of` 决定每张贴图的相对图片路径）。
    pub fn from_registry(registry: &PinRegistry, image_of: impl Fn(&PinState) -> String) -> Self {
        Self {
            version: PIN_MANIFEST_VERSION,
            pins: registry
                .pins()
                .iter()
                .map(|pin| PinRecord {
                    id: pin.id,
                    image: image_of(pin),
                    x: pin.frame.x,
                    y: pin.frame.y,
                    w: pin.frame.w,
                    h: pin.frame.h,
                    scale: pin.scale,
                    alpha: pin.alpha,
                    rotated: pin.rotated % 4,
                    group: pin.group.clone(),
                    click_through: pin.click_through,
                    source_text: pin.source_text.clone(),
                    content: pin.content.clone(),
                })
                .collect(),
            hidden_groups: registry.hidden_groups(),
        }
    }

    /// 清单 → 内存注册表（重启恢复的纯状态半边；窗口重建由桌面层做）。
    pub fn to_registry(&self) -> PinRegistry {
        let mut registry = PinRegistry::new(1);
        for record in &self.pins {
            if let Some(state) = record.to_state() {
                registry.add(state);
            }
        }
        for group in &self.hidden_groups {
            registry.set_group_hidden(group, true);
        }
        registry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u64) -> PinRecord {
        PinRecord {
            id,
            image: format!("pins/pin-{id}.png"),
            content: PinContent::Image,
            x: 100.0 + id as f64,
            y: 200.0,
            w: 320.0,
            h: 180.0,
            scale: 1.2,
            alpha: 0.8,
            rotated: 1,
            group: Some("shots".to_string()),
            click_through: id == 2,
            source_text: Some(format!("来源 {id}")),
        }
    }

    #[test]
    fn manifest_round_trips_json_with_all_fields() {
        let mut manifest = PinManifest::new();
        manifest.pins.push(record(1));
        manifest.pins.push(record(2));
        manifest.set_group_hidden("shots", true);
        let json = manifest.to_json_pretty().expect("序列化");
        let parsed = PinManifest::parse_json(&json).expect("解析");
        assert_eq!(parsed, manifest);
        assert!(json.contains("\"version\": 1"));
        assert!(json.contains("pins/pin-2.png"));
        assert!(json.contains("click_through"));
        assert!(json.contains("rotated"));
    }

    #[test]
    fn restores_registry_from_manifest_without_window_layer() {
        let mut registry = PinRegistry::new(1);
        let mut pin = PinState::new(7, "pin-7", Rect::new(10.0, 20.0, 300.0, 200.0));
        pin.scale = 1.5;
        pin.alpha = 0.6;
        pin.rotated = 3;
        pin.group = Some("g".to_string());
        pin.click_through = true;
        registry.add(pin);
        registry.set_group_hidden("g", true);
        let manifest =
            PinManifest::from_registry(&registry, |pin| format!("pins/{}.png", pin.image_key));
        assert_eq!(manifest.pins[0].image, "pins/pin-7.png");
        // 模拟重启：JSON 落盘 → 读回 → 重建注册表。
        let json = manifest.to_json_pretty().expect("序列化");
        let restored = PinManifest::parse_json(&json).expect("解析").to_registry();
        assert_eq!(restored.len(), 1);
        let pin = &restored.pins()[0];
        assert_eq!(pin.id, 7);
        assert_eq!(pin.frame, Rect::new(10.0, 20.0, 300.0, 200.0));
        assert_eq!(pin.scale, 1.5);
        assert_eq!(pin.alpha, 0.6);
        assert_eq!(pin.rotated, 3);
        assert_eq!(pin.group.as_deref(), Some("g"));
        assert!(pin.click_through);
        assert!(restored.pin_hidden(pin));
    }

    #[test]
    fn sanitize_drops_invalid_duplicate_and_missing_images() {
        let mut manifest = PinManifest::new();
        manifest.pins.push(record(1));
        manifest.pins.push(record(1)); // 重复 id
        manifest.pins.push(record(2));
        let mut bad = record(3);
        bad.w = 0.0;
        manifest.pins.push(bad);
        let mut huge = record(4);
        huge.alpha = 9.0;
        huge.scale = 100.0;
        manifest.pins.push(huge);
        manifest.hidden_groups = vec!["g".into(), " g ".into(), "".into()];

        let dropped = manifest.sanitize(|image| image != "pins/pin-2.png");
        assert_eq!(dropped, vec![1, 2, 3]);
        let ids: Vec<u64> = manifest.pins.iter().map(|record| record.id).collect();
        assert_eq!(ids, vec![1, 4]);
        // record(1) 原样保留；record(4) 的越界 alpha / scale 被钳到 1.0 / 20.0。
        assert_eq!(manifest.pins[0].alpha, 0.8);
        assert_eq!(manifest.pins[0].scale, 1.2);
        assert_eq!(manifest.pins[1].alpha, 1.0);
        assert_eq!(manifest.pins[1].scale, 20.0);
        assert_eq!(manifest.hidden_groups, vec!["g".to_string()]);
    }

    #[test]
    fn legacy_manifest_without_content_reads_as_image_and_new_kinds_round_trip() {
        // 旧版 pins.json（无 content 字段）必须仍能读、按 Image 恢复。
        let legacy = r#"{ "version": 1, "pins": [{ "id": 5, "image": "pins/pin-5.png", "x": 1, "y": 2, "w": 30, "h": 40 }] }"#;
        let parsed = PinManifest::parse_json(legacy).expect("旧清单可解析");
        assert_eq!(parsed.pins[0].content, PinContent::Image);
        let state = parsed.pins[0].to_state().expect("转内存状态");
        assert_eq!(state.content, PinContent::Image);

        // 新类型：写 → 读 → 内存状态保留 content，且 Image 不写 content 字段。
        let mut manifest = PinManifest::new();
        let mut text = record(8);
        text.content = PinContent::Text {
            text: "贴一段中文".into(),
        };
        let mut file = record(9);
        file.content = PinContent::File {
            path: "/tmp/a.png".into(),
        };
        let mut color = record(10);
        color.content = PinContent::Color {
            hex: "#12ab34".into(),
        };
        let image = record(11);
        manifest.pins.extend([text, file, color, image]);
        let json = manifest.to_json_pretty().expect("序列化");
        assert!(json.contains("\"content\""));
        let reparsed = PinManifest::parse_json(&json).expect("解析");
        assert_eq!(reparsed, manifest);
        let registry = reparsed.to_registry();
        let kinds: Vec<&str> = registry
            .pins()
            .iter()
            .map(|pin| pin.content.kind())
            .collect();
        assert_eq!(kinds, vec!["text", "file", "color", "image"]);
        assert_eq!(
            registry.pins()[0].content,
            PinContent::Text {
                text: "贴一段中文".into()
            }
        );
        // Image 记录序列化后不带 content 字段（保持旧形状）。
        let image_record = PinRecord {
            content: PinContent::Image,
            ..record(12)
        };
        let image_json = serde_json::to_string(&image_record).unwrap();
        assert!(!image_json.contains("content"));
    }

    #[test]
    fn parse_rejects_corrupt_json_and_unknown_version() {
        assert!(PinManifest::parse_json("not json").is_err());
        let wrong = r#"{ "version": 99, "pins": [] }"#;
        let error = PinManifest::parse_json(wrong).expect_err("版本不符要报错");
        assert!(error.contains("版本"));
        // 缺省字段（scale / alpha / rotated / group）走默认值。
        let minimal = r#"{ "version": 1, "pins": [{ "id": 5, "image": "pins/pin-5.png", "x": 1, "y": 2, "w": 30, "h": 40 }] }"#;
        let parsed = PinManifest::parse_json(minimal).expect("缺省字段可解析");
        assert_eq!(parsed.pins[0].scale, 1.0);
        assert_eq!(parsed.pins[0].alpha, 1.0);
        assert_eq!(parsed.pins[0].rotated, 0);
        assert!(parsed.pins[0].group.is_none());
    }
}
