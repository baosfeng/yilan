use crate::settings2::keys::key_by_path;

use super::legacy::{parse_bool, parse_legacy_value};
use super::{doc_path, set_path, skipped, KeyReport, Outcome};

/// SQLite `setting` 表行：billing 前缀迁入，其余按键表处理。
pub(super) fn adopt_sqlite_row(
    key: &str,
    raw: &str,
    doc: &mut serde_json::Value,
    entries: &mut Vec<KeyReport>,
    delete_keys: &mut Vec<String>,
) {
    if let Some(rest) = key.strip_prefix("billing.alerts.recovered.") {
        let parts: Vec<&str> = rest.splitn(2, '.').collect();
        if parts.len() != 2 {
            entries.push(skipped(key, Some(raw.to_string())));
            return;
        }
        match parse_bool(raw) {
            Some(true) => {
                let value = format!("{}.{}", parts[0], parts[1]);
                push_recovered_kind(doc, &value);
                delete_keys.push(key.to_string());
                entries.push(KeyReport {
                    key: key.to_string(),
                    old_value: Some(raw.to_string()),
                    new_path: "billing.alerts.recoveredKinds".into(),
                    outcome: Outcome::Adopted,
                });
            }
            Some(false) => {
                // 明确关闭的实例/窗口不需要白名单条目，但行已迁空。
                delete_keys.push(key.to_string());
                entries.push(KeyReport {
                    key: key.to_string(),
                    old_value: Some(raw.to_string()),
                    new_path: "billing.alerts.recoveredKinds".into(),
                    outcome: Outcome::Defaulted,
                });
            }
            None => entries.push(skipped(key, Some(raw.to_string()))),
        }
        return;
    }

    let target = doc_path(key);
    let Some(def) = key_by_path(target) else {
        entries.push(skipped(key, Some(raw.to_string())));
        return;
    };
    if !def.is_writable() {
        entries.push(skipped(key, Some(raw.to_string())));
        return;
    }
    match parse_legacy_value(def.kind, def.default, raw) {
        Some(value) => {
            set_path(doc, target, value);
            delete_keys.push(key.to_string());
            entries.push(KeyReport {
                key: key.to_string(),
                old_value: Some(raw.to_string()),
                new_path: key.to_string(),
                outcome: Outcome::Adopted,
            });
        }
        None => {
            set_path(doc, target, def.default.to_json());
            delete_keys.push(key.to_string());
            entries.push(KeyReport {
                key: key.to_string(),
                old_value: Some(raw.to_string()),
                new_path: key.to_string(),
                outcome: Outcome::Defaulted,
            });
        }
    }
}

/// 契约键路径 -> 模型 JSON 路径；只有少数历史键名与模型字段名不同。
fn push_recovered_kind(doc: &mut serde_json::Value, value: &str) {
    let slot = doc.pointer_mut("/billing/alerts/recoveredKinds");
    match slot {
        Some(serde_json::Value::Array(items)) => {
            if !items.iter().any(|item| item.as_str() == Some(value)) {
                items.push(serde_json::json!(value));
            }
        }
        _ => set_path(
            doc,
            "billing.alerts.recoveredKinds",
            serde_json::json!([value]),
        ),
    }
}
