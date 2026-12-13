//! CLI 报告结构与只读采集。
//!
//! 字段名即 stdout JSON 键，冻结；采集函数接受路径参数，方便单测直接喂临时目录。

use std::path::Path;

use serde::Serialize;
use yilan_core::network::TrafficBaseline;
use yilan_core::settings::Settings;
use yilan_core::token::windows::{window, DAY_MS, LOAD_DAYS};
use yilan_core::token::{totals_in, TokenRange, TokenTotals};
use yilan_platform::paths;
use yilan_store::Store;

use super::{APP_NAME, VERSION};

#[derive(Serialize)]
pub struct VersionReport {
    pub app: &'static str,
    pub version: &'static str,
}

#[derive(Serialize)]
pub struct StatusReport {
    pub app: &'static str,
    pub version: &'static str,
    pub platform: &'static str,
    pub generated_ms: i64,
    pub config_dir: Option<String>,
    pub settings: Option<SettingsSummary>,
    pub traffic_baseline: Option<serde_json::Value>,
    pub clipboard_db: Option<FileSummary>,
}

#[derive(Serialize)]
pub struct SettingsSummary {
    pub path: String,
    pub present: bool,
    pub value: serde_json::Value,
}

#[derive(Serialize)]
pub struct FileSummary {
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
}

#[derive(Serialize)]
pub struct TokenReport {
    pub app: &'static str,
    pub version: &'static str,
    pub generated_ms: i64,
    pub db: Option<String>,
    pub available: bool,
    pub error: Option<String>,
    pub events: usize,
    pub totals: TotalsReport,
}

#[derive(Serialize, Default)]
pub struct TotalsReport {
    pub today: TokenTotals,
    pub days7: TokenTotals,
    pub days30: TokenTotals,
}

#[derive(Serialize)]
pub struct BillingReport {
    pub app: &'static str,
    pub version: &'static str,
    pub generated_ms: i64,
    pub db: Option<String>,
    pub available: bool,
    pub error: Option<String>,
    pub instances: Vec<BillingInstanceReport>,
}

#[derive(Serialize)]
pub struct BillingInstanceReport {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub enabled: bool,
    pub configured: bool,
    pub state: &'static str,
    pub error_kind: Option<String>,
    pub last_success_ms: Option<i64>,
    pub balance: Option<serde_json::Value>,
    pub usage: Option<serde_json::Value>,
}

pub fn config_dir() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|dir| dir.join(paths::APP_DIR))
}

pub fn status_report(now_ms: i64, config_dir: Option<&Path>) -> StatusReport {
    let settings = config_dir.map(|dir| {
        let path = dir.join(paths::SETTINGS_FILE);
        let value = serde_json::to_value(Settings::load_or_default(Some(&path)))
            .unwrap_or(serde_json::Value::Null);
        SettingsSummary {
            present: path.is_file(),
            path: path.display().to_string(),
            value,
        }
    });
    let traffic_baseline = config_dir
        .and_then(|dir| TrafficBaseline::load(&dir.join(paths::TRAFFIC_FILE)))
        .and_then(|baseline| serde_json::to_value(baseline).ok());
    let clipboard_db = config_dir.map(|dir| file_summary(&dir.join(paths::CLIPBOARD_DB)));
    StatusReport {
        app: APP_NAME,
        version: VERSION,
        platform: std::env::consts::OS,
        generated_ms: now_ms,
        config_dir: config_dir.map(|dir| dir.display().to_string()),
        settings,
        traffic_baseline,
        clipboard_db,
    }
}

fn file_summary(path: &Path) -> FileSummary {
    FileSummary {
        path: path.display().to_string(),
        exists: path.is_file(),
        bytes: std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0),
    }
}

pub fn token_report(now_ms: i64, db: Option<&Path>) -> TokenReport {
    let mut report = TokenReport {
        app: APP_NAME,
        version: VERSION,
        generated_ms: now_ms,
        db: db.map(|path| path.display().to_string()),
        available: false,
        error: None,
        events: 0,
        totals: TotalsReport::default(),
    };
    let Some(path) = db.filter(|path| path.is_file()) else {
        return report;
    };
    match Store::open(path) {
        Ok(store) => match store.token_events_since(now_ms - LOAD_DAYS * DAY_MS) {
            Ok(events) => {
                report.available = true;
                report.events = events.len();
                report.totals = TotalsReport {
                    today: totals_in(&events, window(TokenRange::Today, now_ms)),
                    days7: totals_in(&events, window(TokenRange::Days7, now_ms)),
                    days30: totals_in(&events, window(TokenRange::Days30, now_ms)),
                };
            }
            Err(err) => report.error = Some(err.to_string()),
        },
        Err(err) => report.error = Some(err.to_string()),
    }
    report
}

pub fn billing_report(now_ms: i64, db: Option<&Path>) -> BillingReport {
    let mut report = BillingReport {
        app: APP_NAME,
        version: VERSION,
        generated_ms: now_ms,
        db: db.map(|path| path.display().to_string()),
        available: false,
        error: None,
        instances: Vec::new(),
    };
    let Some(path) = db.filter(|path| path.is_file()) else {
        return report;
    };
    let store = match Store::open(path) {
        Ok(store) => store,
        Err(err) => {
            report.error = Some(err.to_string());
            return report;
        }
    };
    let instances = match store.list_instances() {
        Ok(instances) => instances,
        Err(err) => {
            report.error = Some(err.to_string());
            return report;
        }
    };
    report.available = true;
    for record in instances {
        let configured = store
            .credential_ciphertext(&record.instance_id)
            .ok()
            .flatten()
            .is_some();
        let cache = store.cache(&record.instance_id).ok().flatten();
        let error_kind = cache.as_ref().and_then(|row| row.error_kind.clone());
        let last_success_ms = cache.as_ref().and_then(|row| row.last_success_ms);
        let state = if !record.enabled {
            "disabled"
        } else if !configured {
            "unconfigured"
        } else if error_kind.is_some() {
            "error"
        } else if last_success_ms.is_some() {
            "ok"
        } else {
            "idle"
        };
        report.instances.push(BillingInstanceReport {
            id: record.instance_id,
            kind: record.kind_id,
            title: record.title,
            enabled: record.enabled,
            configured,
            state,
            error_kind,
            last_success_ms,
            balance: cache
                .as_ref()
                .and_then(|row| parse_json(row.balance_json.as_deref())),
            usage: cache
                .as_ref()
                .and_then(|row| parse_json(row.usage_json.as_deref())),
        });
    }
    report
}

fn parse_json(raw: Option<&str>) -> Option<serde_json::Value> {
    serde_json::from_str(raw?).ok()
}
