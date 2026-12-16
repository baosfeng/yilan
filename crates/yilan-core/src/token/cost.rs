//! 成本口径：内嵌定价表 + 本地覆盖文件，按模型四段价算金额与缓存节省。
//!
//! 单位：定价表按「USD / 百万 token」记（与 LiteLLM 的 per-token 口径同义，只做缩放），
//! 计算结果直接是金额浮点。`cache_read` / `cache_write` 为 `null` 时按未缓存输入价计 ——
//! 与 LiteLLM 的约定一致，避免缺价被当作 0（白送）。
//!
//! 未定价模型是**显式状态**：查不到价 → `cost == None`、计入 `unpriced_events`，绝不按 0 求和。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::token::model::{TokenEvent, TokenUsage};
use crate::token::windows::Window;

/// 内嵌定价表：只保留本机出现过的模型（来源与口径见 `docs/m13-token/pricing.md`）。
pub const EMBEDDED: &str = include_str!("pricing.json");
/// 本地覆盖文件名：`<config_dir>/yilan/token-pricing.json`。
pub const OVERRIDE_FILE: &str = "token-pricing.json";

const MILLION: f64 = 1_000_000.0;

/// 单个模型的价目（USD / 百万 token）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelPrice {
    /// 该价目取自哪家 provider（文档用，只是备注）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    pub input: f64,
    pub output: f64,
    /// `null` = 与 input 同价。
    #[serde(default)]
    pub cache_read: Option<f64>,
    /// `null` = 与 input 同价。
    #[serde(default)]
    pub cache_write: Option<f64>,
}

impl ModelPrice {
    pub fn cache_read_price(&self) -> f64 {
        self.cache_read.unwrap_or(self.input)
    }

    pub fn cache_write_price(&self) -> f64 {
        self.cache_write.unwrap_or(self.input)
    }
}

/// 定价文件（内嵌表与覆盖表同构；覆盖表可只写要改的模型）。
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct PricingFile {
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub captured_at: Option<String>,
    #[serde(default)]
    pub models: BTreeMap<String, ModelPrice>,
    /// 显式登记的未定价模型（只在文档 / 对账里用；命中覆盖表后即可定价）。
    #[serde(default)]
    pub unpriced: Vec<String>,
}

/// 一次用量事件的金额拆分。
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct CostAmounts {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub total: f64,
    /// 缓存节省 = 缓存读 token × (未缓存价 − 缓存读价)。
    pub cache_saved: f64,
}

/// 一段窗口的成本合计（口径与 `TokenTotals` 对齐）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct TokenCostTotals {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub total: f64,
    pub cache_saved: f64,
    /// 命中定价表的事件数。
    pub priced_events: u64,
    /// 未命中定价表的事件数（金额不计入合计）。
    pub unpriced_events: u64,
}

impl TokenCostTotals {
    pub fn add_amounts(&mut self, amounts: CostAmounts) {
        self.input += amounts.input;
        self.output += amounts.output;
        self.cache_read += amounts.cache_read;
        self.cache_write += amounts.cache_write;
        self.total += amounts.total;
        self.cache_saved += amounts.cache_saved;
        self.priced_events = self.priced_events.saturating_add(1);
    }

    pub fn miss(&mut self) {
        self.unpriced_events = self.unpriced_events.saturating_add(1);
    }

    pub fn add(&mut self, other: &TokenCostTotals) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.total += other.total;
        self.cache_saved += other.cache_saved;
        self.priced_events = self.priced_events.saturating_add(other.priced_events);
        self.unpriced_events = self.unpriced_events.saturating_add(other.unpriced_events);
    }

    /// 窗口内一条事件都没有。
    pub fn is_idle(&self) -> bool {
        self.priced_events == 0 && self.unpriced_events == 0
    }

    /// 有事件但一条都没定上价 → UI 显示「—（未定价）」而不是 0。
    pub fn is_unpriced(&self) -> bool {
        self.priced_events == 0 && self.unpriced_events > 0
    }
}

/// 定价表：内嵌子集 + 覆盖表合并后的结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceTable {
    currency: String,
    captured_at: Option<String>,
    models: BTreeMap<String, ModelPrice>,
    /// 显式登记但表里无价的模型（文档 / UI 提示用）。
    unpriced: Vec<String>,
    /// 覆盖表真正改写过的模型键（优先级可验证）。
    overridden: BTreeSet<String>,
    /// 覆盖文件读取 / 解析失败的原话；`None` = 没有覆盖文件或一切正常。
    override_error: Option<String>,
}

impl PriceTable {
    /// 只读内嵌表。
    pub fn embedded() -> Self {
        Self::from_json(EMBEDDED, None).unwrap_or_default()
    }

    /// 内嵌表 + 覆盖文件（文件不存在 / 损坏时回落内嵌表并记下原因）。
    pub fn load(override_path: Option<&Path>) -> Self {
        let Some(path) = override_path.filter(|path| path.is_file()) else {
            return Self::embedded();
        };
        match std::fs::read_to_string(path) {
            Ok(raw) => match Self::from_json(EMBEDDED, Some(&raw)) {
                Ok(table) => table,
                Err(err) => Self {
                    override_error: Some(format!("{}: {err}", path.display())),
                    ..Self::embedded()
                },
            },
            Err(err) => Self {
                override_error: Some(format!("{}: {err}", path.display())),
                ..Self::embedded()
            },
        }
    }

    /// 纯函数入口：内嵌 JSON + 可选覆盖 JSON。覆盖表逐模型覆盖（不整表替换）。
    pub fn from_json(embedded: &str, override_json: Option<&str>) -> Result<Self, String> {
        let base: PricingFile =
            serde_json::from_str(embedded).map_err(|err| format!("内嵌定价表解析失败：{err}"))?;
        let mut table = Self {
            currency: base.currency.unwrap_or_else(|| "USD".to_string()),
            captured_at: base.captured_at,
            models: base.models,
            unpriced: base.unpriced,
            overridden: BTreeSet::new(),
            override_error: None,
        };
        let Some(raw) = override_json else {
            return Ok(table);
        };
        let overrides: PricingFile =
            serde_json::from_str(raw).map_err(|err| format!("覆盖表解析失败：{err}"))?;
        if let Some(currency) = overrides.currency.filter(|value| !value.trim().is_empty()) {
            table.currency = currency;
        }
        for (model, price) in overrides.models {
            table.unpriced.retain(|item| item != &model);
            table.overridden.insert(model.clone());
            table.models.insert(model, price);
        }
        Ok(table)
    }

    /// 有覆盖文件但没读成功时的原话（UI / CLI 展示，不静默）。
    pub fn override_error(&self) -> Option<&str> {
        self.override_error.as_deref()
    }

    pub fn currency(&self) -> &str {
        &self.currency
    }

    pub fn captured_at(&self) -> Option<&str> {
        self.captured_at.as_deref()
    }

    pub fn price(&self, model: &str) -> Option<&ModelPrice> {
        self.models.get(model)
    }

    pub fn contains(&self, model: &str) -> bool {
        self.models.contains_key(model)
    }

    pub fn model_count(&self) -> usize {
        self.models.len()
    }

    /// 显式登记的未定价模型（命中覆盖表后仍留档，只作提示）。
    pub fn unpriced(&self) -> &[String] {
        &self.unpriced
    }

    pub fn overridden(&self) -> &BTreeSet<String> {
        &self.overridden
    }

    /// 单条用量的金额；模型不在表里 → `None`（调用方记 `unpriced`）。
    pub fn cost(&self, model: &str, usage: &TokenUsage) -> Option<CostAmounts> {
        let price = self.models.get(model)?;
        let input = usage.uncached_in as f64 * price.input / MILLION;
        let output = usage.output as f64 * price.output / MILLION;
        let read_price = price.cache_read_price();
        let cache_read = usage.cache_read as f64 * read_price / MILLION;
        let cache_write = usage.cache_write as f64 * price.cache_write_price() / MILLION;
        // 缓存读比未缓存便宜才是节省；价目倒挂时为 0，不产生负节省。
        let cache_saved = usage.cache_read as f64 * (price.input - read_price).max(0.0) / MILLION;
        Some(CostAmounts {
            input,
            output,
            cache_read,
            cache_write,
            total: input + output + cache_read + cache_write,
            cache_saved,
        })
    }
}

/// 进程内生效的定价表（GUI / 命令默认用它；覆盖表由启动时安装）。
static ACTIVE: OnceLock<PriceTable> = OnceLock::new();

/// 当前生效的定价表：未安装时用内嵌表。
pub fn table() -> &'static PriceTable {
    ACTIVE.get_or_init(PriceTable::embedded)
}

/// 安装带覆盖表的定价表（只生效一次；CLI 一次性进程与 GUI 启动各调一次即可）。
pub fn install(table: PriceTable) -> bool {
    ACTIVE.set(table).is_ok()
}

/// 窗口内成本合计。
pub fn totals_in(table: &PriceTable, events: &[TokenEvent], window: Window) -> TokenCostTotals {
    let mut totals = TokenCostTotals::default();
    for event in events {
        if !window.contains(event.ts_ms) {
            continue;
        }
        match table.cost(&event.model, &event.usage) {
            Some(amounts) => totals.add_amounts(amounts),
            None => totals.miss(),
        }
    }
    totals
}

/// 窗口内成本按模型拆分（键 = 模型名）。
pub fn by_model(
    table: &PriceTable,
    events: &[TokenEvent],
    window: Window,
) -> BTreeMap<String, TokenCostTotals> {
    let mut groups: BTreeMap<String, TokenCostTotals> = BTreeMap::new();
    for event in events {
        if !window.contains(event.ts_ms) {
            continue;
        }
        let slot = groups.entry(event.model.clone()).or_default();
        match table.cost(&event.model, &event.usage) {
            Some(amounts) => slot.add_amounts(amounts),
            None => slot.miss(),
        }
    }
    groups
}

/// 窗口内没有定价的模型名（去重、升序），给 UI 的「未定价：N 个模型」用。
pub fn unpriced_models(table: &PriceTable, events: &[TokenEvent], window: Window) -> Vec<String> {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for event in events {
        if window.contains(event.ts_ms) && !table.contains(&event.model) {
            names.insert(event.model.as_str());
        }
    }
    names.into_iter().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::model::TokenUsage;

    fn usage(uncached_in: u64, output: u64, cache_read: u64, cache_write: u64) -> TokenUsage {
        TokenUsage {
            uncached_in,
            output,
            cache_read,
            cache_write,
        }
    }

    fn event(model: &str, ts_ms: i64, usage: TokenUsage) -> TokenEvent {
        TokenEvent {
            session_id: "s".to_string(),
            cwd: "/w/a".to_string(),
            provider: "deepseek-account".to_string(),
            model: model.to_string(),
            ts_ms,
            usage,
        }
    }

    fn window(start_ms: i64, end_ms: i64) -> Window {
        Window { start_ms, end_ms }
    }

    fn close(left: f64, right: f64) {
        assert!((left - right).abs() < 1e-12, "{left} != {right}");
    }

    #[test]
    fn embedded_table_parses_with_currency_and_four_prices() {
        let table = PriceTable::embedded();
        assert_eq!(table.currency(), "USD");
        assert_eq!(table.captured_at(), Some("2026-12-16"));
        assert_eq!(table.model_count(), 6);
        let flash = table
            .price("deepseek-v4.1-flash")
            .expect("应该有 flash 价目");
        close(flash.input, 0.3);
        close(flash.output, 1.2);
        close(flash.cache_read_price(), 0.006);
        // cache_write 为 null → 与 input 同价（LiteLLM 约定）
        close(flash.cache_write_price(), 0.3);
        assert_eq!(table.unpriced().len(), 3);
        assert!(!table.contains("deepseek-v4.1-flash-eco"));
        assert_eq!(table.override_error(), None);
    }

    #[test]
    fn cost_splits_four_families_and_cache_saving() {
        let table = PriceTable::embedded();
        let amounts = table
            .cost("deepseek-flash", &usage(1_000_000, 1_000_000, 1_000_000, 0))
            .expect("应能定价");
        close(amounts.input, 0.15);
        close(amounts.output, 0.6);
        close(amounts.cache_read, 0.003);
        close(amounts.cache_write, 0.0);
        close(amounts.total, 0.753);
        close(amounts.cache_saved, 0.147);
    }

    #[test]
    fn cache_write_uses_input_price_when_unlisted() {
        let table = PriceTable::embedded();
        let amounts = table
            .cost("deepseek-flash", &usage(0, 0, 0, 1_000_000))
            .expect("应能定价");
        close(amounts.cache_write, 0.15);
    }

    #[test]
    fn cache_saving_never_negative_when_prices_inverted() {
        let table = PriceTable::from_json(
            r#"{"models":{"m":{"input":0.1,"output":0.2,"cache_read":0.3}}}"#,
            None,
        )
        .unwrap();
        let amounts = table.cost("m", &usage(0, 0, 1_000_000, 0)).unwrap();
        close(amounts.cache_saved, 0.0);
    }

    #[test]
    fn unpriced_model_is_none_and_never_counted_as_zero() {
        let table = PriceTable::embedded();
        assert_eq!(
            table.cost("deepseek-v4.1-flash-eco", &usage(10, 10, 10, 0)),
            None
        );
        let events = vec![
            event("deepseek-v4.1-flash-eco", 100, usage(1_000, 0, 0, 0)),
            event("deepseek-flash", 100, usage(1_000_000, 0, 0, 0)),
        ];
        let totals = totals_in(&table, &events, window(0, 1_000));
        assert_eq!(totals.priced_events, 1);
        assert_eq!(totals.unpriced_events, 1);
        close(totals.total, 0.15);
        assert!(!totals.is_unpriced());

        let only_unpriced = totals_in(&table, &events[..1], window(0, 1_000));
        close(only_unpriced.total, 0.0);
        assert!(only_unpriced.is_unpriced());
        assert!(!only_unpriced.is_idle());
        assert!(TokenCostTotals::default().is_idle());
    }

    #[test]
    fn override_shadows_embedded_and_can_price_unknown_model() {
        let raw = r#"{
          "models": {
            "deepseek-v4.1-flash": {"input": 7.0, "output": 21.0, "cache_read": 0.7},
            "deepseek-v4.1-flash-eco": {"input": 1.0, "output": 2.0}
          }
        }"#;
        let table = PriceTable::from_json(EMBEDDED, Some(raw)).unwrap();
        close(table.price("deepseek-v4.1-flash").unwrap().input, 7.0);
        close(
            table
                .price("deepseek-v4.1-flash")
                .unwrap()
                .cache_read_price(),
            0.7,
        );
        assert!(table.overridden().contains("deepseek-v4.1-flash"));
        assert!(table.contains("deepseek-v4.1-flash-eco"));
        assert!(!table
            .unpriced()
            .contains(&"deepseek-v4.1-flash-eco".to_string()));
        // 覆盖表没写 currency 时保留内嵌的 USD
        assert_eq!(table.currency(), "USD");
    }

    #[test]
    fn override_can_switch_currency_and_bad_json_is_error() {
        let table = PriceTable::from_json(EMBEDDED, Some(r#"{"currency":"CNY"}"#)).unwrap();
        assert_eq!(table.currency(), "CNY");
        let table = PriceTable::from_json(EMBEDDED, Some(r#"{"currency":"  "}"#)).unwrap();
        assert_eq!(table.currency(), "USD");
        assert!(PriceTable::from_json(EMBEDDED, Some("{oops")).is_err());
    }

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("yilan-pricing-{tag}-{nanos}.json"))
    }

    #[test]
    fn load_reads_override_file_and_records_corruption() {
        let missing = PriceTable::load(Some(&temp_path("missing")));
        assert_eq!(missing.override_error(), None);
        assert_eq!(missing.model_count(), 6);

        let path = temp_path("override");
        std::fs::write(
            &path,
            r#"{"models":{"deepseek-flash":{"input":1.0,"output":2.0}}}"#,
        )
        .unwrap();
        let loaded = PriceTable::load(Some(&path));
        close(loaded.price("deepseek-flash").unwrap().input, 1.0);
        assert_eq!(loaded.override_error(), None);

        std::fs::write(&path, "{broken").unwrap();
        let broken = PriceTable::load(Some(&path));
        assert!(broken.override_error().is_some());
        // 覆盖表坏了也回落内嵌表，不静默把成本算成 0
        close(broken.price("deepseek-flash").unwrap().input, 0.15);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn totals_filter_window_and_by_model_groups() {
        let table = PriceTable::embedded();
        let events = vec![
            event("deepseek-flash", 100, usage(1_000_000, 0, 0, 0)),
            event("deepseek-flash", 200, usage(0, 0, 1_000_000, 0)),
            event("beam", 300, usage(1_000_000, 0, 0, 0)),
            event("beam", 9_000, usage(1_000_000, 0, 0, 0)),
        ];
        let totals = totals_in(&table, &events, window(0, 1_000));
        close(totals.total, 0.15 + 0.003 + 0.25);
        assert_eq!(totals.priced_events, 3);

        let groups = by_model(&table, &events, window(0, 1_000));
        assert_eq!(groups.len(), 2);
        close(groups["deepseek-flash"].total, 0.153);
        close(groups["beam"].total, 0.25);
    }

    #[test]
    fn unpriced_models_are_deduped_sorted_and_windowed() {
        let table = PriceTable::embedded();
        let events = vec![
            event("zeta-unknown", 100, usage(1, 0, 0, 0)),
            event("alpha-unknown", 100, usage(1, 0, 0, 0)),
            event("alpha-unknown", 200, usage(1, 0, 0, 0)),
            event("deepseek-flash", 100, usage(1, 0, 0, 0)),
            event("outside-unknown", 9_000, usage(1, 0, 0, 0)),
        ];
        assert_eq!(
            unpriced_models(&table, &events, window(0, 1_000)),
            vec!["alpha-unknown".to_string(), "zeta-unknown".to_string()]
        );
    }
}
