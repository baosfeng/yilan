//! CLI 报告结构与只读采集。
//!
//! 字段名即 stdout JSON 键，冻结；采集函数接受路径参数，方便单测直接喂临时目录。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use yilan_core::network::TrafficBaseline;
use yilan_core::settings::Settings;
use yilan_core::token::blocks::{self, TokenBlockReport};
use yilan_core::token::cost::{self, PriceTable, TokenCostTotals};
use yilan_core::token::windows::{self, window, DAY_MS, LOAD_DAYS};
use yilan_core::token::{
    provider_of, source_of, totals_in, TokenEvent, TokenRange, TokenSource, TokenTotals, TokenUsage,
};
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
    /// 按来源汇总（DSH / Claude Code / Codex / OpenCode；只列窗口内有事件的来源）。
    pub sources: Vec<SourceReport>,
}

/// 单个来源的三窗口汇总与成本口径（与顶层 totals / cost 同构）。
#[derive(Serialize)]
pub struct SourceReport {
    pub source: String,
    pub label: String,
    /// 加载窗口（近 30 天）内该来源的事件数。
    pub events: usize,
    pub totals: TotalsReport,
    pub cost: CostReport,
}

#[derive(Serialize, Default)]
pub struct TotalsReport {
    pub today: TokenTotals,
    pub days7: TokenTotals,
    pub days30: TokenTotals,
}

/// 三个窗口的成本 + 币种 + 定价覆盖情况。
#[derive(Serialize, Deserialize, Default)]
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
    /// 生效快照来源：`embedded`（内嵌 / 离线）或 `cache`（远端缓存）。
    #[serde(default)]
    pub pricing_source: Option<String>,
    /// 生效快照抓取时间（UTC epoch ms）：内嵌 = 抓取常量，缓存 = 文件 mtime。
    #[serde(default)]
    pub pricing_updated_ms: Option<i64>,
    /// 生效快照可定价的模型数（不含本机钉值与覆盖）。
    #[serde(default)]
    pub snapshot_models: Option<usize>,
}

/// 会话行（`--cli token --csv` 的列与它同源）。
#[derive(Serialize)]
pub struct SessionReport {
    pub source: String,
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

/// 首次（DB 已存在但 0 事件 0 扫描标记）做一次有上限的本地播种索引；之后只读缓存。
fn seed_if_needed(now_ms: i64, db: Option<&Path>) {
    if let Some(path) = db.filter(|path| path.is_file()) {
        if let Err(err) = crate::token::index::ensure_seeded(path, now_ms) {
            eprintln!("yilan: token 首次索引跳过：{err}");
        }
    }
}

/// CLI `--cli token`：按 `offline` 决定是否走缓存 / 在线刷新；失败回落内嵌，不报错。
pub fn token_report_cli(now_ms: i64, db: Option<&Path>, offline: bool) -> TokenReport {
    let opened = open_plain_store(db).ok().flatten();
    token_report_cli_with_store(now_ms, db, offline, opened.as_ref())
}

/// CLI 入口（静态加密）：store 由调用方按口令解锁后传入；加密库不做首次播种。
pub fn token_report_cli_with_store(
    now_ms: i64,
    db: Option<&Path>,
    offline: bool,
    store: Option<&Store>,
) -> TokenReport {
    let plain =
        db.is_some_and(|path| path.is_file() && !yilan_store::cipher::is_encrypted_db(path));
    if plain {
        seed_if_needed(now_ms, db);
    }
    let override_path = crate::token::pricing::override_path();
    let table = if offline {
        PriceTable::load(override_path.as_deref())
    } else {
        let cache_path = crate::token::pricing::cache_path();
        crate::token::pricing::load_pricing(
            now_ms,
            override_path.as_deref(),
            cache_path.as_deref(),
            false,
            crate::token::pricing::fetch_snapshot,
        )
    };
    token_report_with_store(now_ms, db, table, store)
}

/// 读 `<config_dir>/yilan/token-pricing.json` 覆盖表后的 Token 报告（内嵌快照，不走缓存 / 网络）。
pub fn token_report(now_ms: i64, db: Option<&Path>) -> TokenReport {
    seed_if_needed(now_ms, db);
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
    token_report_with_table(now_ms, db, table)
}

/// 指定定价表的版本（缓存刷新 / 内嵌回落都汇到这里）；明文库自开自用。
pub fn token_report_with_table(now_ms: i64, db: Option<&Path>, table: PriceTable) -> TokenReport {
    match open_plain_store(db) {
        Ok(store) => token_report_with_store(now_ms, db, table, store.as_ref()),
        Err(err) => {
            let mut report = empty_token_report(now_ms, db, &table);
            report.error = Some(err);
            report
        }
    }
}

fn empty_token_report(now_ms: i64, db: Option<&Path>, table: &PriceTable) -> TokenReport {
    TokenReport {
        app: APP_NAME,
        version: VERSION,
        generated_ms: now_ms,
        db: db.map(|path| path.display().to_string()),
        available: false,
        error: None,
        events: 0,
        totals: TotalsReport::default(),
        cost: cost_report(table, &[], now_ms),
        blocks: blocks::report(table, now_ms, &[]),
        sessions: Vec::new(),
        daily: Vec::new(),
        sources: Vec::new(),
    }
}

/// 指定定价表 + 已打开的库（明文 / 已解锁加密库）的 Token 报告。
pub fn token_report_with_store(
    now_ms: i64,
    db: Option<&Path>,
    table: PriceTable,
    store: Option<&Store>,
) -> TokenReport {
    let mut report = empty_token_report(now_ms, db, &table);
    let Some(store) = store else {
        return report;
    };
    match store.token_events_since(now_ms - LOAD_DAYS * DAY_MS) {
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
            report.sources = source_rows(&table, &events, now_ms);
        }
        Err(err) => report.error = Some(err.to_string()),
    }
    report
}

/// 打开明文库（文件不存在 = Ok(None)）；加密库 / 损坏库返回中文错误。
pub(crate) fn open_plain_store(db: Option<&Path>) -> Result<Option<Store>, String> {
    let Some(path) = db.filter(|path| path.is_file()) else {
        return Ok(None);
    };
    Store::open(path).map(Some).map_err(|err| err.to_string())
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
        pricing_source: Some(table.source().to_string()),
        pricing_updated_ms: table.last_updated_ms(),
        snapshot_models: Some(table.snapshot_model_count()),
    }
}

/// 按来源汇总（近 30 天加载窗口；每个来源的 totals / cost 与顶层口径一致）。
fn source_rows(table: &PriceTable, events: &[TokenEvent], now_ms: i64) -> Vec<SourceReport> {
    let mut groups: BTreeMap<TokenSource, Vec<&TokenEvent>> = BTreeMap::new();
    for event in events {
        groups.entry(source_of(event)).or_default().push(event);
    }
    let mut rows: Vec<SourceReport> = groups
        .into_iter()
        .map(|(source, items)| {
            let events: Vec<TokenEvent> = items.into_iter().cloned().collect();
            SourceReport {
                source: source.as_str().to_string(),
                label: source.label().to_string(),
                events: events.len(),
                totals: TotalsReport {
                    today: totals_in(&events, window(TokenRange::Today, now_ms)),
                    days7: totals_in(&events, window(TokenRange::Days7, now_ms)),
                    days30: totals_in(&events, window(TokenRange::Days30, now_ms)),
                },
                cost: cost_report(table, &events, now_ms),
            }
        })
        .collect();
    rows.sort_by(|left, right| {
        right
            .totals
            .days30
            .usage
            .total()
            .cmp(&left.totals.days30.usage.total())
            .then_with(|| left.source.cmp(&right.source))
    });
    rows
}

struct SessionAcc {
    source: TokenSource,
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
    let mut groups: BTreeMap<(TokenSource, String), SessionAcc> = BTreeMap::new();
    for event in events {
        if !days30.contains(event.ts_ms) {
            continue;
        }
        let source = source_of(event);
        let acc = groups
            .entry((source, event.session_id.clone()))
            .or_insert_with(|| SessionAcc {
                source,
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
        acc.providers.insert(provider_of(event).to_string());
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
        .map(|((_, session_id), acc)| SessionReport {
            source: acc.source.as_str().to_string(),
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
            .then_with(|| left.source.cmp(&right.source))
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
pub const TOKEN_CSV_HEADER: &str = "session_id,project,cwd,providers,models,requests,uncached_in,output,cache_read,cache_write,total_tokens,cost,currency,unpriced_requests,first_ms,last_ms,source";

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
            row.source.clone(),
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
    match open_plain_store(db) {
        Ok(store) => billing_report_with_store(now_ms, db, store.as_ref()),
        Err(err) => {
            let mut report = empty_billing_report(now_ms, db);
            report.error = Some(err);
            report
        }
    }
}

fn empty_billing_report(now_ms: i64, db: Option<&Path>) -> BillingReport {
    BillingReport {
        app: APP_NAME,
        version: VERSION,
        generated_ms: now_ms,
        db: db.map(|path| path.display().to_string()),
        available: false,
        error: None,
        instances: Vec::new(),
    }
}

/// 已打开的库（明文 / 已解锁加密库）→ 额度缓存报告。
pub fn billing_report_with_store(
    now_ms: i64,
    db: Option<&Path>,
    store: Option<&Store>,
) -> BillingReport {
    let mut report = empty_billing_report(now_ms, db);
    let Some(store) = store else {
        return report;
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

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::token::{TokenRange, TokenUsage};

    fn temp_db(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "yilan-report-src-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("clipboard.db");
        (dir, db)
    }

    fn event(
        session: &str,
        provider: &str,
        model: &str,
        ts_ms: i64,
        usage: TokenUsage,
    ) -> TokenEvent {
        TokenEvent {
            session_id: session.to_string(),
            cwd: "/w/app".to_string(),
            provider: provider.to_string(),
            model: model.to_string(),
            ts_ms,
            usage,
        }
    }

    #[test]
    fn token_report_groups_sources_and_keeps_provider_untagged() {
        let now = 1_700_000_000_000i64;
        let (dir, db) = temp_db("group");
        let store = Store::open(&db).unwrap();
        store
            .insert_token_events(&[
                event(
                    "dsh-1",
                    "deepseek-account",
                    "deepseek-flash",
                    now - 1_000,
                    TokenUsage {
                        uncached_in: 1_000_000,
                        output: 0,
                        cache_read: 0,
                        cache_write: 0,
                    },
                ),
                event(
                    "cc-1",
                    "@claude-code/anthropic",
                    "claude-sonnet-4-5",
                    now - 1_000,
                    TokenUsage {
                        uncached_in: 10,
                        output: 5,
                        cache_read: 0,
                        cache_write: 0,
                    },
                ),
                event(
                    "codex-1",
                    "@codex/openai",
                    "deepseek-v4-flash",
                    now - 2_000,
                    TokenUsage {
                        uncached_in: 100,
                        output: 10,
                        cache_read: 0,
                        cache_write: 0,
                    },
                ),
            ])
            .unwrap();
        let report = token_report_with(now, Some(&db), None);
        assert!(report.available);
        assert_eq!(report.events, 3);
        assert_eq!(report.sources.len(), 3);
        let dsh = report
            .sources
            .iter()
            .find(|row| row.source == "dsh")
            .unwrap();
        assert_eq!(dsh.label, "DSH");
        assert_eq!(dsh.events, 1);
        assert_eq!(dsh.totals.today.requests, 1);
        assert_eq!(dsh.cost.today.priced_events, 1);
        let claude = report
            .sources
            .iter()
            .find(|row| row.source == "claude-code")
            .unwrap();
        assert_eq!(claude.label, "Claude Code");
        // 全量 LiteLLM 快照生效后，claude-sonnet-4-5 由未定价变为可定价：
        // 10 × 3/M + 5 × 15/M = 0.000105 USD。
        assert_eq!(claude.cost.today.priced_events, 1);
        assert_eq!(claude.cost.today.unpriced_events, 0);
        assert!(claude.cost.unpriced_models.is_empty());
        assert!(
            (claude.cost.today.total - 0.000105).abs() < 1e-12,
            "claude total {}",
            claude.cost.today.total
        );
        let codex = report
            .sources
            .iter()
            .find(|row| row.source == "codex")
            .unwrap();
        assert_eq!(codex.label, "Codex");
        assert_eq!(codex.totals.today.requests, 1);
        assert!(codex.cost.today.priced_events == 1);
        // 顶层 totals 仍为全量；sources 之和与之相等。
        let sum: u64 = report
            .sources
            .iter()
            .map(|row| row.totals.days30.usage.total())
            .sum();
        assert_eq!(report.totals.days30.usage.total(), sum);
        // 会话来源与会话 providers（去掉 @source/ 标签）。
        let cc = report
            .sessions
            .iter()
            .find(|row| row.session_id == "cc-1")
            .unwrap();
        assert_eq!(cc.source, "claude-code");
        assert_eq!(cc.providers, vec!["anthropic".to_string()]);
        assert_eq!(cc.unpriced_requests, 0);
        assert!((cc.cost.expect("claude 快照可定价") - 0.000105).abs() < 1e-12);
        let dsh_session = report
            .sessions
            .iter()
            .find(|row| row.session_id == "dsh-1")
            .unwrap();
        assert_eq!(dsh_session.source, "dsh");
        assert_eq!(dsh_session.providers, vec!["deepseek-account".to_string()]);
        // CSV：表头追加 source，行尾同源。
        let csv = token_csv(&report);
        let header = csv.lines().next().unwrap();
        assert_eq!(header, TOKEN_CSV_HEADER);
        assert!(header.ends_with(",source"));
        let cc_line = csv
            .lines()
            .find(|line| line.starts_with("cc-1,"))
            .expect("cc 行");
        assert!(cc_line.ends_with(",claude-code"), "{cc_line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_source_reports_do_not_appear() {
        let now = 1_700_000_000_000i64;
        let (dir, db) = temp_db("empty");
        let store = Store::open(&db).unwrap();
        store
            .insert_token_events(&[event(
                "dsh-1",
                "deepseek-account",
                "deepseek-flash",
                now - 1_000,
                TokenUsage {
                    uncached_in: 5,
                    output: 1,
                    cache_read: 0,
                    cache_write: 0,
                },
            )])
            .unwrap();
        let report = token_report_with(now, Some(&db), None);
        assert_eq!(report.sources.len(), 1);
        assert_eq!(report.sources[0].source, "dsh");
        // token_report_with 不播种（只有 CLI 的 token_report 才走首次播种）。
        let _ = TokenRange::Today;
        assert_eq!(report.daily.len(), DAILY_ROWS as usize);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
