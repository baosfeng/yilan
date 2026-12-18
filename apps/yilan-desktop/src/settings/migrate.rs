//! 设置迁移执行层（契约 §4.3，硬约束在文末「已拍板」段）。
//!
//! 顺序硬要求：**先写 JSON 成功，再改 SQLite**。删除失败时把迁移标记清空并记
//! `migration.lastError`，下次启动重跑（旧行仍在，计划幂等）。
//! `traffic.json` 是运行态基线，不迁；运行态键由 core 的键表白名单排除。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use yilan_core::settings2::migrate::{plan, LegacyInput, MigrationReport};
use yilan_core::settings2::{SettingsV2, VERSION};
use yilan_platform::paths;
use yilan_store::Store;

use super::{read_value, write_atomic};

const REPORT_DIR: &str = "legacy";
const REPORT_FILE: &str = "migration-report.json";
const LEGACY_TABLE_PREFIX: &str = "billing.alerts.";

/// 一次迁移的结果（不含任何偏好值，只有计数与报告）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationOutcome {
    pub version: u32,
    pub no_op: bool,
    pub adopted: usize,
    pub skipped: usize,
    pub deleted_rows: usize,
    pub error: Option<String>,
}

impl MigrationOutcome {
    fn no_op() -> Self {
        Self {
            version: VERSION,
            no_op: true,
            adopted: 0,
            skipped: 0,
            deleted_rows: 0,
            error: None,
        }
    }

    fn failed(error: impl Into<String>) -> Self {
        Self {
            version: VERSION,
            no_op: false,
            adopted: 0,
            skipped: 0,
            deleted_rows: 0,
            error: Some(error.into()),
        }
    }
}

/// SQLite `setting` 表的最小端口：迁移只读、只删，不写。
pub trait SettingRows {
    fn read_alerts(&self) -> Result<Vec<(String, String)>, String>;
    fn delete(&self, keys: &[String]) -> Result<usize, String>;
}

/// 真实实现：`billing.alerts.*` 行（其余键不在迁移范围，也不删）。
pub struct SqliteRows<'a>(pub &'a Store);

impl SettingRows for SqliteRows<'_> {
    fn read_alerts(&self) -> Result<Vec<(String, String)>, String> {
        self.0
            .settings_with_prefix(LEGACY_TABLE_PREFIX)
            .map_err(|err| err.to_string())
    }

    fn delete(&self, keys: &[String]) -> Result<usize, String> {
        let mut deleted = 0;
        for key in keys {
            match self.0.setting_delete(key) {
                Ok(true) => deleted += 1,
                Ok(false) => {}
                Err(err) => return Err(format!("删除 {key} 失败：{err}")),
            }
        }
        Ok(deleted)
    }
}

/// 没有数据库时的空端口。
pub struct NoRows;

impl SettingRows for NoRows {
    fn read_alerts(&self) -> Result<Vec<(String, String)>, String> {
        Ok(Vec::new())
    }

    fn delete(&self, _keys: &[String]) -> Result<usize, String> {
        Ok(0)
    }
}

/// 启动时执行一次；任何失败只记日志，不阻断启动。
pub fn run_at_startup() {
    let Some(path) = paths::settings_path() else {
        eprintln!("yilan: 拿不到配置目录，跳过设置迁移");
        return;
    };
    let traffic_present = paths::traffic_path()
        .map(|path| path.exists())
        .unwrap_or(false);
    let outcome = match paths::clipboard_db_path() {
        // 加密库（G9-B）在解锁前读不了：旧设置行迁移等下次解锁后再做，不阻断启动。
        Some(db) if db.exists() && yilan_store::cipher::is_encrypted_db(&db) => {
            run_with(&path, &NoRows, traffic_present)
        }
        Some(db) if db.exists() => match Store::open(&db) {
            Ok(store) => run_with(&path, &SqliteRows(&store), traffic_present),
            Err(err) => MigrationOutcome::failed(format!("打开设置库失败：{err}")),
        },
        _ => run_with(&path, &NoRows, traffic_present),
    };
    if let Some(error) = outcome.error.as_deref() {
        eprintln!("yilan: 设置迁移未完成（下次启动重试）：{error}");
    } else if outcome.no_op {
        eprintln!("yilan: 设置已是 v{}，迁移跳过", outcome.version);
    } else {
        eprintln!(
            "yilan: 设置迁移完成：采用 {} 条、跳过 {} 条、删除 {} 行",
            outcome.adopted, outcome.skipped, outcome.deleted_rows
        );
    }
}

/// 可测入口：路径与行来源都由调用方给。
pub fn run_with<S: SettingRows>(
    settings_path: &Path,
    rows: &S,
    traffic_present: bool,
) -> MigrationOutcome {
    let input = LegacyInput {
        settings: read_value(settings_path),
        sqlite_rows: match rows.read_alerts() {
            Ok(rows) => rows,
            Err(err) => return MigrationOutcome::failed(format!("读取设置表失败：{err}")),
        },
        legacy_preferences: BTreeMap::new(),
        traffic_json_present: traffic_present,
    };
    let plan = plan(&input);
    if plan.report.no_op {
        return MigrationOutcome::no_op();
    }
    let adopted = plan
        .report
        .entries
        .iter()
        .filter(|entry| entry.outcome != yilan_core::settings2::Outcome::Skipped)
        .count();
    let skipped = plan.report.entries.len().saturating_sub(adopted);

    // 1) 先写 JSON：失败则 SQLite 一行都不动。
    if let Err(err) = write_atomic(settings_path, &plan.next) {
        return MigrationOutcome::failed(format!("写入 settings.json 失败：{err}"));
    }

    // 2) JSON 落盘成功之后才删除已迁走的行。
    match rows.delete(&plan.delete_sqlite_keys) {
        Ok(deleted) => {
            write_report(settings_path, &plan.report);
            MigrationOutcome {
                version: VERSION,
                no_op: false,
                adopted,
                skipped,
                deleted_rows: deleted,
                error: None,
            }
        }
        Err(err) => {
            // 旧行还在：清空标记，下次启动重跑；偏好已写进 JSON，不会丢。
            let mut retry = plan.next.clone();
            retry.migration.legacy_preferences = String::new();
            retry.migration.from_sqlite = false;
            retry.migration.last_error = Some(err.clone());
            let _ = write_atomic(settings_path, &retry);
            MigrationOutcome::failed(format!("清空设置表失败：{err}"))
        }
    }
}

/// 迁移清单落盘：`yilan/legacy/migration-report.json`（契约 §4.4）。
fn write_report(settings_path: &Path, report: &MigrationReport) {
    let Some(dir) = report_dir(settings_path) else {
        return;
    };
    if let Err(err) = std::fs::create_dir_all(&dir) {
        eprintln!("yilan: 创建迁移报告目录失败 {err}");
        return;
    }
    let text = match serde_json::to_string_pretty(report) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("yilan: 迁移报告序列化失败 {err}");
            return;
        }
    };
    if let Err(err) = std::fs::write(dir.join(REPORT_FILE), text) {
        eprintln!("yilan: 写迁移报告失败 {err}");
    }
}

pub fn report_dir(settings_path: &Path) -> Option<PathBuf> {
    settings_path.parent().map(|dir| dir.join(REPORT_DIR))
}

pub fn read_report(settings_path: &Path) -> Option<MigrationReport> {
    let path = report_dir(settings_path)?.join(REPORT_FILE);
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// 迁移状态汇总（设置页「关于」只读展示）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationStatus {
    pub version: u32,
    pub report: Option<MigrationReport>,
    pub error: Option<String>,
}

pub fn status(settings_path: Option<&Path>, settings: &SettingsV2) -> MigrationStatus {
    MigrationStatus {
        version: settings.version,
        report: settings_path.and_then(read_report),
        error: settings.migration.last_error.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("yilan-migrate-{tag}-{nanos}"))
            .join("settings.json")
    }

    struct Rows {
        rows: Mutex<Vec<(String, String)>>,
        fail_delete: AtomicBool,
        json_written_first: AtomicBool,
        settings_path: PathBuf,
    }

    impl Rows {
        fn boxed(settings_path: &Path, rows: Vec<(&str, &str)>) -> Self {
            Self {
                rows: Mutex::new(
                    rows.into_iter()
                        .map(|(key, value)| (key.to_string(), value.to_string()))
                        .collect(),
                ),
                fail_delete: AtomicBool::new(false),
                json_written_first: AtomicBool::new(false),
                settings_path: settings_path.to_path_buf(),
            }
        }
    }

    impl SettingRows for Rows {
        fn read_alerts(&self) -> Result<Vec<(String, String)>, String> {
            Ok(self.rows.lock().unwrap().clone())
        }

        fn delete(&self, keys: &[String]) -> Result<usize, String> {
            // 断言顺序：删之前 JSON 已经写成功且带标记。
            let text = std::fs::read_to_string(&self.settings_path).unwrap_or_default();
            self.json_written_first.store(
                text.contains("\"legacyPreferences\": \"1\"") && text.contains("\"version\": 2"),
                Ordering::SeqCst,
            );
            if self.fail_delete.load(Ordering::SeqCst) {
                return Err("database is locked".into());
            }
            let mut rows = self.rows.lock().unwrap();
            let mut deleted = 0;
            for key in keys {
                if let Some(index) = rows.iter().position(|(existing, _)| existing == key) {
                    rows.remove(index);
                    deleted += 1;
                }
            }
            Ok(deleted)
        }
    }

    fn write_v1(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let v1 = serde_json::json!({
            "menubar": { "enabled": ["downlink", "cpu"], "unitCompact": true },
            "clipboard": { "maxItems": 42, "pausedUntil": 123.0, "captureMode": "on_demand" }
        });
        std::fs::write(path, serde_json::to_string_pretty(&v1).unwrap()).unwrap();
    }

    #[test]
    fn v1_settings_and_sqlite_rows_are_adopted() {
        let path = temp_path("adopt");
        write_v1(&path);
        let rows = Rows::boxed(
            &path,
            vec![
                ("billing.alerts.enabled", "false"),
                ("billing.alerts.recovery.minPercent", "25"),
            ],
        );
        let outcome = run_with(&path, &rows, true);
        assert_eq!(outcome.error, None);
        assert!(!outcome.no_op);
        assert_eq!(outcome.deleted_rows, 2);
        assert!(rows.rows.lock().unwrap().is_empty(), "迁走的行要删");

        let saved = crate::settings::read_value(&path).unwrap();
        assert_eq!(saved["version"], 2);
        assert_eq!(saved["menuBar"]["metrics"][0], "downlink");
        assert_eq!(saved["menuBar"]["unitStyle"], "short");
        assert_eq!(saved["clipboard"]["maxItems"], 42);
        assert_eq!(saved["billing"]["alerts"]["enabled"], false);
        assert_eq!(saved["billing"]["alerts"]["recovery"]["minPercent"], 25.0);
        assert_eq!(saved["migration"]["legacyPreferences"], "1");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn json_is_written_before_sqlite_delete() {
        let path = temp_path("order");
        write_v1(&path);
        let rows = Rows::boxed(&path, vec![("billing.alerts.enabled", "false")]);
        run_with(&path, &rows, false);
        assert!(
            rows.json_written_first.load(Ordering::SeqCst),
            "删除前必须已经写完 JSON"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn second_run_is_a_no_op_with_identical_file() {
        let path = temp_path("idempotent");
        write_v1(&path);
        let rows = Rows::boxed(&path, vec![("billing.alerts.enabled", "false")]);
        let first = run_with(&path, &rows, false);
        assert!(!first.no_op);
        let after_first = std::fs::read_to_string(&path).unwrap();
        let second = run_with(&path, &rows, false);
        assert!(second.no_op, "带标记后第二次必须 no-op");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn runtime_keys_are_excluded_from_migration() {
        let path = temp_path("runtime");
        write_v1(&path);
        let rows = Rows::boxed(&path, Vec::new());
        let outcome = run_with(&path, &rows, true);
        assert!(!outcome.no_op);
        let saved = crate::settings::read_value(&path).unwrap();
        assert_eq!(
            saved["clipboard"]["pausedUntil"], 0.0,
            "运行态值 123.0 不能迁入，字段保持默认"
        );
        let report = read_report(&path).unwrap();
        let dropped: Vec<&str> = report
            .entries
            .iter()
            .filter(|entry| entry.outcome == yilan_core::settings2::Outcome::Skipped)
            .map(|entry| entry.key.as_str())
            .collect();
        assert!(dropped.contains(&"clipboard.pausedUntil"));
        assert!(
            dropped.contains(&"traffic.json"),
            "traffic.json 只记报告不迁"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn delete_failure_unmarks_migration_for_retry() {
        let path = temp_path("retry");
        write_v1(&path);
        let rows = Rows::boxed(&path, vec![("billing.alerts.enabled", "false")]);
        rows.fail_delete.store(true, Ordering::SeqCst);
        let outcome = run_with(&path, &rows, false);
        assert!(outcome.error.is_some());
        let saved = crate::settings::read_value(&path).unwrap();
        assert_eq!(
            saved["migration"]["legacyPreferences"], "",
            "删除失败要清空标记，下次重试"
        );
        assert_eq!(
            saved["billing"]["alerts"]["enabled"], false,
            "偏好已写进 JSON"
        );
        assert_eq!(rows.rows.lock().unwrap().len(), 1, "行保留待重试");

        rows.fail_delete.store(false, Ordering::SeqCst);
        let retry = run_with(&path, &rows, false);
        assert_eq!(retry.error, None);
        assert_eq!(retry.deleted_rows, 1);
        assert!(rows.rows.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn status_reports_version_report_and_error() {
        let path = temp_path("status");
        write_v1(&path);
        let rows = Rows::boxed(&path, Vec::new());
        run_with(&path, &rows, false);
        let settings = crate::settings::read_settings(&path);
        let status = status(Some(&path), &settings);
        assert_eq!(status.version, VERSION);
        assert!(status.report.is_some());
        assert!(!status.report.unwrap().no_op);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
