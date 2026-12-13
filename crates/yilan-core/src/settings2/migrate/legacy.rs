use crate::settings2::keys::{is_migratable_key, is_runtime_key, key_by_path, KeyDefault, KeyKind};

use std::collections::BTreeSet;

use super::{doc_path, report, set_path, skipped, KeyReport, Outcome};

/// v1 `settings.json`：只认 menubar / clipboard 两段（契约 §4.1）。
pub(super) fn adopt_v1_settings(
    raw: &serde_json::Value,
    doc: &mut serde_json::Value,
    entries: &mut Vec<KeyReport>,
    dropped: &mut BTreeSet<String>,
) {
    let Some(object) = raw.as_object() else {
        return;
    };
    for (section, value) in object {
        match section.as_str() {
            "version" => {}
            "menubar" => adopt_v1_menubar(value, doc, entries),
            "clipboard" => adopt_v1_clipboard(value, doc, entries, dropped),
            other => entries.push(KeyReport {
                key: other.to_string(),
                old_value: Some(value.to_string()),
                new_path: "-".into(),
                outcome: Outcome::Skipped,
            }),
        }
    }
}

fn adopt_v1_menubar(
    value: &serde_json::Value,
    doc: &mut serde_json::Value,
    entries: &mut Vec<KeyReport>,
) {
    let Some(object) = value.as_object() else {
        return;
    };
    if let Some(enabled) = object.get("enabled") {
        entries.push(report(
            "menubar.enabled",
            enabled,
            "menuBar.metrics",
            Outcome::Adopted,
        ));
        set_path(doc, "menuBar.metrics", enabled.clone());
    }
    if let Some(compact) = object.get("unitCompact").and_then(|value| value.as_bool()) {
        let style = if compact { "short" } else { "full" };
        entries.push(KeyReport {
            key: "menubar.unitCompact".into(),
            old_value: Some(compact.to_string()),
            new_path: "menuBar.unitStyle".into(),
            outcome: Outcome::Adopted,
        });
        set_path(doc, "menuBar.unitStyle", serde_json::json!(style));
    }
}

fn adopt_v1_clipboard(
    value: &serde_json::Value,
    doc: &mut serde_json::Value,
    entries: &mut Vec<KeyReport>,
    dropped: &mut BTreeSet<String>,
) {
    let Some(object) = value.as_object() else {
        return;
    };
    for (field, raw) in object {
        let path = format!("clipboard.{field}");
        // v1 的 hotkey 是嵌套对象，v2 拆成 modifiers / key 两把键。
        if field == "hotkey" {
            if let Some(hotkey) = raw.as_object() {
                if let Some(modifiers) = hotkey.get("modifiers") {
                    set_path(doc, "clipboard.hotkey.modifiers", modifiers.clone());
                    entries.push(report(
                        "clipboard.hotkey.modifiers",
                        modifiers,
                        "clipboard.hotkey.modifiers",
                        Outcome::Adopted,
                    ));
                }
                if let Some(key) = hotkey.get("key") {
                    set_path(doc, "clipboard.hotkey.key", key.clone());
                    entries.push(report(
                        "clipboard.hotkey.key",
                        key,
                        "clipboard.hotkey.key",
                        Outcome::Adopted,
                    ));
                }
            }
            continue;
        }
        if is_runtime_key(&path) {
            dropped.insert(path.clone());
            entries.push(KeyReport {
                key: path,
                old_value: Some(raw.to_string()),
                new_path: "-".into(),
                outcome: Outcome::Skipped,
            });
            continue;
        }
        if key_by_path(&path).is_none() {
            entries.push(KeyReport {
                key: path,
                old_value: Some(raw.to_string()),
                new_path: "-".into(),
                outcome: Outcome::Skipped,
            });
            continue;
        }
        // JSON 值直接搬；类型不符时交给最终 from_value + normalized 回落默认。
        entries.push(report(&path, raw, &path, Outcome::Adopted));
        set_path(doc, &path, raw.clone());
    }
}

/// 老偏好域：白名单 = 键表内且可迁；非法值回默认（契约 §4.3 第 4 条）。
pub(super) fn adopt_preference(
    key: &str,
    raw: &str,
    doc: &mut serde_json::Value,
    entries: &mut Vec<KeyReport>,
    dropped: &mut BTreeSet<String>,
) {
    if is_runtime_key(key) {
        dropped.insert(key.to_string());
        entries.push(skipped(key, Some(raw.to_string())));
        return;
    }
    if !is_migratable_key(key) {
        entries.push(skipped(key, Some(raw.to_string())));
        return;
    }
    let Some(def) = key_by_path(key) else {
        entries.push(skipped(key, Some(raw.to_string())));
        return;
    };
    if !def.is_writable() {
        entries.push(skipped(key, Some(raw.to_string())));
        return;
    }
    match parse_legacy_value(def.kind, def.default, raw) {
        Some(value) => {
            set_path(doc, doc_path(key), value);
            entries.push(KeyReport {
                key: key.to_string(),
                old_value: Some(raw.to_string()),
                new_path: key.to_string(),
                outcome: Outcome::Adopted,
            });
        }
        None => {
            set_path(doc, doc_path(key), def.default.to_json());
            entries.push(KeyReport {
                key: key.to_string(),
                old_value: Some(raw.to_string()),
                new_path: key.to_string(),
                outcome: Outcome::Defaulted,
            });
        }
    }
}

pub(super) fn parse_legacy_value(
    kind: KeyKind,
    default: KeyDefault,
    raw: &str,
) -> Option<serde_json::Value> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    match kind {
        KeyKind::Bool => parse_bool(raw).map(serde_json::Value::from),
        KeyKind::Int => raw.parse::<i64>().ok().map(serde_json::Value::from),
        KeyKind::Float => raw.parse::<f64>().ok().map(serde_json::Value::from),
        KeyKind::Text | KeyKind::Enum(_) => Some(serde_json::Value::String(raw.to_string())),
        KeyKind::List => parse_list(raw),
        KeyKind::Map => serde_json::from_str(raw).ok(),
        KeyKind::Secret | KeyKind::File => {
            let _ = default;
            None
        }
    }
}

pub(super) fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub(super) fn parse_list(raw: &str) -> Option<serde_json::Value> {
    let trimmed = raw.trim();
    if trimmed.starts_with('[') {
        let parsed: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        return parsed.is_array().then_some(parsed);
    }
    let items: Vec<serde_json::Value> = trimmed
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| serde_json::Value::String(item.to_string()))
        .collect();
    Some(serde_json::Value::Array(items))
}
