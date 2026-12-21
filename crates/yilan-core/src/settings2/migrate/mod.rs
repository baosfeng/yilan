//! 迁移计划（纯函数，零 IO）：旧数据 -> v2 设置 + 丢弃的运行态键 + 报告。
//!
//! 契约 §4.3 的 7 步里，本模块只负责「算什么」；导出 plist、写 JSON、删 SQLite 行、
//! 落盘报告由 desktop 层执行。计划幂等：同一输入重复调用结果一致；已是 v2 + 标记时 no-op。

mod legacy;
mod sqlite;

#[cfg(test)]
mod tests;

use legacy::{adopt_preference, adopt_v1_settings};
use sqlite::adopt_sqlite_row;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{SettingsV2, VERSION};

/// 旧数据的三处来源 + 老偏好域。全部由调用方读好后传入，本模块不摸文件。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LegacyInput {
    /// 现 `settings.json` 原始 JSON（v1 或 v2）。
    pub settings: Option<serde_json::Value>,
    /// `clipboard.db` 的 `setting` 表行（key, value 原文）。
    pub sqlite_rows: Vec<(String, String)>,
    /// 老仓 `com.bsfeng.yilan` 偏好域（key, value 原文）；空表示域不存在。
    pub legacy_preferences: BTreeMap<String, String>,
    /// `traffic.json` 是否存在：运行态基线，只记报告、不迁。
    pub traffic_json_present: bool,
}

/// 单个键的迁移结果。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// 旧值合法且已采用。
    Adopted,
    /// 旧值非法 / 缺失，按默认值落库。
    Defaulted,
    /// 白名单外 / 运行态 / 不迁键。
    Skipped,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KeyReport {
    /// 旧键（或旧数据来源名）。
    pub key: String,
    /// 旧值原文；不存在时为 `None`。
    pub old_value: Option<String>,
    /// v2 的点号路径；跳过时为 `"-"`。
    pub new_path: String,
    pub outcome: Outcome,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationReport {
    pub version: u32,
    /// 已是 v2 且带迁移标记时为 true，条目为空。
    pub no_op: bool,
    pub entries: Vec<KeyReport>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MigrationPlan {
    /// 新的 v2 结构（已归一化）。
    pub next: SettingsV2,
    /// 被白名单排除、要丢弃的运行态键。
    pub dropped: Vec<String>,
    /// JSON 写成功后可删除的 `setting` 表行。
    pub delete_sqlite_keys: Vec<String>,
    pub report: MigrationReport,
}

/// 生成迁移计划。
pub fn plan(input: &LegacyInput) -> MigrationPlan {
    let current = current_v2(input.settings.as_ref());
    let already_migrated = current
        .as_ref()
        .is_some_and(|settings| settings.migration.legacy_preferences == "1");
    if already_migrated {
        let next = current.unwrap_or_default().normalized();
        return MigrationPlan {
            next,
            dropped: Vec::new(),
            delete_sqlite_keys: Vec::new(),
            report: MigrationReport {
                version: VERSION,
                no_op: true,
                entries: Vec::new(),
            },
        };
    }

    let mut entries: Vec<KeyReport> = Vec::new();
    let mut dropped: BTreeSet<String> = BTreeSet::new();
    let mut delete_keys: Vec<String> = Vec::new();

    // 起点：v2 文件在其上增量；v1 或缺文件从默认值起。
    let mut doc = match &current {
        Some(settings) => settings.to_value(),
        None => SettingsV2::default().to_value(),
    };
    if current.is_none() {
        if let Some(raw) = &input.settings {
            adopt_v1_settings(raw, &mut doc, &mut entries, &mut dropped);
        }
    }

    for (key, value) in &input.legacy_preferences {
        adopt_preference(key, value, &mut doc, &mut entries, &mut dropped);
    }

    let mut rows = input.sqlite_rows.clone();
    rows.sort_by(|left, right| left.0.cmp(&right.0));
    for (key, value) in &rows {
        adopt_sqlite_row(key, value, &mut doc, &mut entries, &mut delete_keys);
    }

    if input.traffic_json_present {
        entries.push(KeyReport {
            key: "traffic.json".into(),
            old_value: Some("present".into()),
            new_path: "-".into(),
            outcome: Outcome::Skipped,
        });
    }

    let mut next = SettingsV2::from_value(&doc).normalized();
    next.version = VERSION;
    next.migration.legacy_preferences = "1".into();
    next.migration.from_sqlite = !delete_keys.is_empty();

    let dropped: Vec<String> = dropped.into_iter().collect();
    delete_keys.sort();
    delete_keys.dedup();

    MigrationPlan {
        next,
        dropped,
        delete_sqlite_keys: delete_keys,
        report: MigrationReport {
            version: VERSION,
            no_op: false,
            entries,
        },
    }
}

/// 带 `version >= 2` 的 JSON 才当作 v2+ 起点（v3 同样适用）；v1 或缺字段走默认值 + 逐键采用。
fn current_v2(raw: Option<&serde_json::Value>) -> Option<SettingsV2> {
    let raw = raw?;
    if raw
        .get("version")
        .and_then(|value| value.as_u64())
        .is_none_or(|version| version < 2)
    {
        return None;
    }
    Some(SettingsV2::from_value(raw).normalized())
}

fn report(key: &str, value: &serde_json::Value, new_path: &str, outcome: Outcome) -> KeyReport {
    KeyReport {
        key: key.to_string(),
        old_value: Some(value.to_string()),
        new_path: new_path.to_string(),
        outcome,
    }
}

fn skipped(key: &str, old_value: Option<String>) -> KeyReport {
    KeyReport {
        key: key.to_string(),
        new_path: "-".into(),
        old_value,
        outcome: Outcome::Skipped,
    }
}

/// 老偏好字符串 -> JSON 值；类型不符返回 `None`（调用方回默认）。
fn doc_path(key: &str) -> &str {
    match key {
        // 契约第 1 行没有 `general.` 前缀，模型为了分段放在 general 下。
        "launchAtStartup" => "general.launchAtStartup",
        // 契约第 75 行是只读文件名，模型放在 about 段。
        "version.env" => "about.versionEnv",
        other => other,
    }
}

/// 在 JSON 文档上按点号路径赋值（中间层不存在时创建对象）。
fn set_path(doc: &mut serde_json::Value, path: &str, value: serde_json::Value) {
    let segments: Vec<&str> = path.split('.').collect();
    let Some((last, parents)) = segments.split_last() else {
        return;
    };
    let mut cursor = doc;
    for segment in parents {
        if !cursor.is_object() {
            *cursor = serde_json::json!({});
        }
        cursor = cursor
            .as_object_mut()
            .expect("上面已保证是对象")
            .entry((*segment).to_string())
            .or_insert_with(|| serde_json::json!({}));
    }
    if !cursor.is_object() {
        *cursor = serde_json::json!({});
    }
    cursor
        .as_object_mut()
        .expect("上面已保证是对象")
        .insert((*last).to_string(), value);
}
