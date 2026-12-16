//! CLI 报告结构与只读采集。
//!
//! 字段名即 stdout JSON 键，冻结；采集函数接受路径参数，方便单测直接喂临时目录。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use yilan_core::network::TrafficBaseline;
use yilan_core::settings::Settings;
use yilan_core::token::blocks::{self, TokenBlockReport};
use yilan_core::token::cost::{self, PriceTable, TokenCostTotals};
use yilan_core::token::windows::{self, window, DAY_MS, LOAD_DAYS};
use yilan_core::token::{totals_in, TokenEvent, TokenRange, TokenTotals, TokenUsage};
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
    /// 成本（窗口口径与 totals 一一对应，币种由定价表声明）。
    pub cost: CostReport,
    /// 当前 5 小时滚动窗口：已用 / 逐小时 / burn rate / 块结束预测。
    pub blocks: TokenBlockReport,
    /// 会话维度导出（近 30 天，按用量降序）。
    pub sessions: Vec<SessionReport>,
    /// 逐日成本（近 30 天，供对账 / 报表）。
    pub daily: Vec<DailyReport>,
}

#[derive(Serialize, Default)]
pub struct TotalsReport {
    pub today: TokenTotals,
    pub days7: TokenTotals,
    pub days30: TokenTotals,
}

/// 三个窗口的成本 + 币种 + 定价覆盖情况。
#[derive(Serialize, Default)]
pub struct CostReport {
    pub currency: String,
    pub captured_at: Option<String>,
    pub today: TokenCostTotals,
    pub days7: TokenCostTotals,
    pub days30: TokenCostTotals,
    /// 窗口内没有定价的模型（金额不计入，绝不按 0 求和）。
    pub unpriced_models: Vec<String>,
    /// 覆盖表读取 / 解析失败时的原话。
    pub override_error: Option<String>,
}

/// 会话行（`--cli token --csv` 的列与它同源）。
#[derive(Serialize)]
pub struct SessionReport {
    pub session_id: String,
    pub project: String,
    pub cwd: String,
    pub providers: Vec<String>,
    pub models: Vec<String>,
    pub usage: TokenUsage,
    pub requests: u64,
    pub first_ms: i64,
    pub last_ms: i64,
    /// 该会话已定价事件的金额；全部未定价 → `null`。
    pub cost: Option<f64>,
    pub unpriced_requests: u64,
}

/// 逐日行（对账用；与 ccusage daily 的字段口径一致）。
#[derive(Serialize)]
pub struct DailyReport {
    pub date: String,
    pub usage: TokenUsage,
    pub requests: u64,
    pub cost: Option<f64>,
    pub unpriced_requests: u64,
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

/// 成本 / 5 小时块 / 会话 / 逐日的导出条数（逐日固定近 30 天）。
pub const DAILY_ROWS: i64 = 30;

/// 读 `<config_dir>/yilan/token-pricing.json` 覆盖表后的 Token 报告。
pub fn token_report(now_ms: i64, db: Option<&Path>) -> TokenReport {
    let override_path = config_dir().map(|dir| dir.join(cost::OVERRIDE_FILE));
    token_report_with(now_ms, db, override_path.as_deref())
}

/// 指定覆盖表路径的版本（单测 / 脚本可喂临时文件）。
pub fn token_report_with(
    now_ms: i64,
    db: Option<&Path>,
    override_path: Option<&Path>,
) -> TokenReport {
    let table = PriceTable::load(override_path);
    let mut report = TokenReport {
        app: APP_NAME,
        version: VERSION,
        generated_ms: now_ms,
        db: db.map(|path| path.display().to_string()),
        available: false,
        error: None,
        events: 0,
        totals: TotalsReport::default(),
        cost: cost_report(&table, &[], now_ms),
        blocks: blocks::report(&table, now_ms, &[]),
        sessions: Vec::new(),
        daily: Vec::new(),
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
                report.cost = cost_report(&table, &events, now_ms);
                report.blocks = blocks::report(&table, now_ms, &events);
                report.sessions = session_rows(&table, &events, now_ms);
                report.daily = daily_rows(&table, &events, now_ms, DAILY_ROWS);
            }
            Err(err) => report.error = Some(err.to_string()),
        },
        Err(err) => report.error = Some(err.to_string()),
    }
    report
}

/// 三个窗口的成本：口径与 `totals` 一一对应。
fn cost_report(table: &PriceTable, events: &[TokenEvent], now_ms: i64) -> CostReport {
    let days30 = window(TokenRange::Days30, now_ms);
    CostReport {
        currency: table.currency().to_string(),
        captured_at: table.captured_at().map(str::to_string),
        today: cost::totals_in(table, events, window(TokenRange::Today, now_ms)),
        days7: cost::totals_in(table, events, window(TokenRange::Days7, now_ms)),
        days30: cost::totals_in(table, events, days30),
        unpriced_models: cost::unpriced_models(table, events, days30),
        override_error: table.override_error().map(str::to_string),
    }
}

struct SessionAcc {
    project: String,
    cwd: String,
    providers: BTreeSet<String>,
    models: BTreeSet<String>,
    usage: TokenUsage,
    requests: u64,
    first_ms: i64,
    last_ms: i64,
    cost: TokenCostTotals,
}

/// 会话维度（近 30 天，按用量降序；同量按 session_id 升序保证输出稳定）。
fn session_rows(table: &PriceTable, events: &[TokenEvent], now_ms: i64) -> Vec<SessionReport> {
    let days30 = window(TokenRange::Days30, now_ms);
    let mut groups: BTreeMap<String, SessionAcc> = BTreeMap::new();
    for event in events {
        if !days30.contains(event.ts_ms) {
            continue;
        }
        let acc = groups
            .entry(event.session_id.clone())
            .or_insert_with(|| SessionAcc {
                project: project_name(&event.cwd),
                cwd: event.cwd.clone(),
                providers: BTreeSet::new(),
                models: BTreeSet::new(),
                usage: TokenUsage::default(),
                requests: 0,
                first_ms: event.ts_ms,
                last_ms: event.ts_ms,
                cost: TokenCostTotals::default(),
            });
        acc.usage.add(&event.usage);
        acc.requests = acc.requests.saturating_add(1);
        acc.providers.insert(event.provider.clone());
        acc.models.insert(event.model.clone());
        acc.first_ms = acc.first_ms.min(event.ts_ms);
        acc.last_ms = acc.last_ms.max(event.ts_ms);
        match table.cost(&event.model, &event.usage) {
            Some(amounts) => acc.cost.add_amounts(amounts),
            None => acc.cost.miss(),
        }
    }
    let mut rows: Vec<SessionReport> = groups
        .into_iter()
        .map(|(session_id, acc)| SessionReport {
            session_id,
            project: acc.project,
            cwd: acc.cwd,
            providers: acc.providers.into_iter().collect(),
            models: acc.models.into_iter().collect(),
            usage: acc.usage,
            requests: acc.requests,
            first_ms: acc.first_ms,
            last_ms: acc.last_ms,
            cost: (acc.cost.priced_events > 0).then_some(acc.cost.total),
            unpriced_requests: acc.cost.unpriced_events,
        })
        .collect();
    rows.sort_by(|left, right| {
        right
            .usage
            .total()
            .cmp(&left.usage.total())
            .then_with(|| left.session_id.cmp(&right.session_id))
    });
    rows
}

/// 逐日用量与成本（含今日，与 ccusage daily 同口径）。
fn daily_rows(
    table: &PriceTable,
    events: &[TokenEvent],
    now_ms: i64,
    days: i64,
) -> Vec<DailyReport> {
    let count = days.max(1);
    let today = windows::day_start_ms(now_ms);
    (0..count)
        .map(|index| {
            let start_ms = today - (count - 1 - index) * DAY_MS;
            let span = windows::Window {
                start_ms,
                end_ms: start_ms + DAY_MS,
            };
            let totals = totals_in(events, span);
            let cost = cost::totals_in(table, events, span);
            DailyReport {
                date: windows::day_date_label(start_ms),
                usage: totals.usage,
                requests: totals.requests,
                cost: (cost.priced_events > 0).then_some(cost.total),
                unpriced_requests: cost.unpriced_events,
            }
        })
        .collect()
}

/// 路径最后一段（空 cwd → 「—」）。
fn project_name(cwd: &str) -> String {
    cwd.rsplit('/')
        .find(|part| !part.is_empty())
        .unwrap_or("—")
        .to_string()
}

/// CSV 表头（字段顺序冻结；新增列只能追加在末尾）。
pub const TOKEN_CSV_HEADER: &str = "session_id,project,cwd,providers,models,requests,uncached_in,output,cache_read,cache_write,total_tokens,cost,currency,unpriced_requests,first_ms,last_ms";

/// 会话维度的 CSV 导出：表头 + 每会话一行，字段稳定、金额缺价为空白（不补 0）。
pub fn token_csv(report: &TokenReport) -> String {
    let mut out = String::with_capacity(TOKEN_CSV_HEADER.len() + report.sessions.len() * 160);
    out.push_str(TOKEN_CSV_HEADER);
    out.push('\n');
    for row in &report.sessions {
        let cells = [
            row.session_id.clone(),
            row.project.clone(),
            row.cwd.clone(),
            row.providers.join("|"),
            row.models.join("|"),
            row.requests.to_string(),
            row.usage.uncached_in.to_string(),
            row.usage.output.to_string(),
            row.usage.cache_read.to_string(),
            row.usage.cache_write.to_string(),
            row.usage.total().to_string(),
            row.cost
                .map(|value| format!("{value:.6}"))
                .unwrap_or_default(),
            report.cost.currency.clone(),
            row.unpriced_requests.to_string(),
            row.first_ms.to_string(),
            row.last_ms.to_string(),
        ];
        let line: Vec<String> = cells.iter().map(|cell| csv_field(cell)).collect();
        out.push_str(&line.join(","));
        out.push('\n');
    }
    out
}

/// CSV 转义：含逗号 / 引号 / 换行的字段加双引号，内部引号翻倍。
fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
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
