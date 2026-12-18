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

use crate::token::litellm::{self, Snapshot};
use crate::token::model::{TokenEvent, TokenUsage};
use crate::token::windows::Window;

/// 本机钉值表（6 个有价 + 3 个显式无价；来源与口径见 `docs/m13-token/pricing.md`）。
pub const EMBEDDED: &str = include_str!("pricing.json");
/// 内嵌 LiteLLM 全量快照（gzip 精简）；来源 / 许可见 `LITELLM_LICENSE.txt`。
pub const EMBEDDED_SNAPSHOT_GZ: &[u8] = include_bytes!("pricing.litellm.min.json.gz");
/// 运行时快照缓存文件名：`<config_dir>/yilan/pricing.litellm.json`。
pub const SNAPSHOT_FILE: &str = "pricing.litellm.json";
/// 快照缓存有效期：24 小时。
pub const SNAPSHOT_TTL_MS: i64 = litellm::SNAPSHOT_TTL_MS;
/// 内嵌快照抓取时间（UTC epoch ms）。
pub const EMBEDDED_SNAPSHOT_UPDATED_MS: i64 = litellm::EMBEDDED_CAPTURED_MS;
/// 本地覆盖文件名：`<config_dir>/yilan/token-pricing.json`。
pub const OVERRIDE_FILE: &str = "token-pricing.json";

/// 当前生效的快照来自哪里。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PriceSource {
    #[default]
    Embedded,
    Cache,
}

impl PriceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Embedded => "embedded",
            Self::Cache => "cache",
        }
    }
}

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

/// 定价表：本机钉值 + LiteLLM 快照（内嵌或远端缓存）+ 用户覆盖合并后的结果。
///
/// 查表优先级：用户覆盖 > 本机钉值（旧 9 个 id 的旧口径）> 显式 unpriced > 快照。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceTable {
    currency: String,
    captured_at: Option<String>,
    /// 本机钉值（键已归一）。
    pins: BTreeMap<String, ModelPrice>,
    /// 显式登记但表里无价的模型（文档 / UI 提示用）。
    unpriced: Vec<String>,
    /// 用户覆盖（键已归一）；优先于钉值与快照。
    overrides: BTreeMap<String, ModelPrice>,
    /// 覆盖表真正改写过的模型键（保留用户写法，供优先级验证）。
    overridden: BTreeSet<String>,
    /// 覆盖文件读取 / 解析失败的原话；`None` = 没有覆盖文件或一切正常。
    override_error: Option<String>,
    /// 生效的 LiteLLM 快照（内嵌或远端缓存）。
    snapshot: Snapshot,
    snapshot_source: PriceSource,
    /// 快照抓取时间（UTC epoch ms）：内嵌 = 抓取常量，缓存 = 文件 mtime。
    snapshot_updated_ms: Option<i64>,
    /// 缓存快照无效时的原因（已回落内嵌）。
    snapshot_error: Option<String>,
}

impl PriceTable {
    /// 只读内嵌表：本机钉值 + 内嵌 LiteLLM 全量快照。
    pub fn embedded() -> Self {
        let snapshot = Snapshot::from_gz(EMBEDDED_SNAPSHOT_GZ).unwrap_or_default();
        let snapshot_error = snapshot
            .is_empty()
            .then(|| "内嵌定价快照解压 / 解析失败".to_string());
        Self::build(
            snapshot,
            PriceSource::Embedded,
            Some(EMBEDDED_SNAPSHOT_UPDATED_MS),
            snapshot_error,
        )
        .unwrap_or_default()
    }

    fn build(
        snapshot: Snapshot,
        source: PriceSource,
        updated_ms: Option<i64>,
        snapshot_error: Option<String>,
    ) -> Result<Self, String> {
        let base: PricingFile =
            serde_json::from_str(EMBEDDED).map_err(|err| format!("内嵌定价表解析失败：{err}"))?;
        Ok(Self {
            currency: base.currency.unwrap_or_else(|| "USD".to_string()),
            captured_at: base.captured_at,
            pins: base
                .models
                .into_iter()
                .map(|(model, price)| (litellm::normalize_model(&model), price))
                .collect(),
            unpriced: base.unpriced,
            overrides: BTreeMap::new(),
            overridden: BTreeSet::new(),
            override_error: None,
            snapshot,
            snapshot_source: source,
            snapshot_updated_ms: updated_ms,
            snapshot_error,
        })
    }

    /// 内嵌表 + 覆盖文件（不读远端缓存；离线 / 旧行为）。
    pub fn load(override_path: Option<&Path>) -> Self {
        Self::load_layers(override_path, None)
    }

    /// 钉值 + 可选远端缓存快照（LiteLLM JSON + 抓取时间 ms）+ 覆盖文件。
    /// 缓存无效时回落内嵌快照并记 `snapshot_error`；覆盖文件损坏时记 `override_error`。
    pub fn load_layers(override_path: Option<&Path>, cached_snapshot: Option<(&str, i64)>) -> Self {
        let mut table = Self::embedded();
        if let Some((raw, updated_ms)) = cached_snapshot {
            match Snapshot::parse(raw) {
                Ok(snapshot) if !snapshot.is_empty() => {
                    table.snapshot = snapshot;
                    table.snapshot_source = PriceSource::Cache;
                    table.snapshot_updated_ms = Some(updated_ms);
                    table.snapshot_error = None;
                }
                Ok(_) => table.snapshot_error = Some("定价缓存快照为空".to_string()),
                Err(err) => table.snapshot_error = Some(err),
            }
        }
        let Some(path) = override_path.filter(|path| path.is_file()) else {
            return table;
        };
        match std::fs::read_to_string(path) {
            Ok(raw) => {
                if let Err(err) = table.apply_overrides(&raw) {
                    table.override_error = Some(format!("{}: {err}", path.display()));
                }
            }
            Err(err) => table.override_error = Some(format!("{}: {err}", path.display())),
        }
        table
    }

    /// 纯函数入口：钉值 JSON + 可选覆盖 JSON。覆盖表逐模型覆盖（不整表替换）；同样带内嵌快照。
    pub fn from_json(embedded: &str, override_json: Option<&str>) -> Result<Self, String> {
        let base: PricingFile =
            serde_json::from_str(embedded).map_err(|err| format!("内嵌定价表解析失败：{err}"))?;
        let snapshot = Snapshot::from_gz(EMBEDDED_SNAPSHOT_GZ).unwrap_or_default();
        let mut table = Self {
            currency: base.currency.unwrap_or_else(|| "USD".to_string()),
            captured_at: base.captured_at,
            pins: base
                .models
                .into_iter()
                .map(|(model, price)| (litellm::normalize_model(&model), price))
                .collect(),
            unpriced: base.unpriced,
            overrides: BTreeMap::new(),
            overridden: BTreeSet::new(),
            override_error: None,
            snapshot,
            snapshot_source: PriceSource::Embedded,
            snapshot_updated_ms: Some(EMBEDDED_SNAPSHOT_UPDATED_MS),
            snapshot_error: None,
        };
        if let Some(raw) = override_json {
            table
                .apply_overrides(raw)
                .map_err(|err| format!("覆盖表解析失败：{err}"))?;
        }
        Ok(table)
    }

    fn apply_overrides(&mut self, raw: &str) -> Result<(), String> {
        let overrides: PricingFile = serde_json::from_str(raw).map_err(|err| err.to_string())?;
        if let Some(currency) = overrides.currency.filter(|value| !value.trim().is_empty()) {
            self.currency = currency;
        }
        for (model, price) in overrides.models {
            let key = litellm::normalize_model(&model);
            self.unpriced
                .retain(|item| litellm::normalize_model(item) != key);
            self.overridden.insert(model);
            self.overrides.insert(key, price);
        }
        Ok(())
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

    /// 生效快照来源：`embedded` 或 `cache`。
    pub fn source(&self) -> &'static str {
        self.snapshot_source.as_str()
    }

    /// 生效快照的抓取时间（UTC epoch ms）。
    pub fn last_updated_ms(&self) -> Option<i64> {
        self.snapshot_updated_ms
    }

    pub fn snapshot_model_count(&self) -> usize {
        self.snapshot.len()
    }

    pub fn pinned_count(&self) -> usize {
        self.pins.len()
    }

    /// 缓存快照无效时的原因（已回落内嵌）；`None` = 正常。
    pub fn snapshot_error(&self) -> Option<&str> {
        self.snapshot_error.as_deref()
    }

    /// 按模型 id 查价：用户覆盖 > unpriced > 钉值 > 快照（精确 / 去前缀 / 后缀索引）。
    pub fn price(&self, model: &str) -> Option<&ModelPrice> {
        let key = litellm::normalize_model(model);
        if let Some(price) = self.overrides.get(&key) {
            return Some(price);
        }
        if self
            .unpriced
            .iter()
            .any(|item| litellm::normalize_model(item) == key)
        {
            return None;
        }
        if let Some(price) = self.pins.get(&key) {
            return Some(price);
        }
        self.snapshot.get(&key)
    }

    pub fn contains(&self, model: &str) -> bool {
        self.price(model).is_some()
    }

    /// 可定价的模型数（快照 + 钉值 + 覆盖去重后）。
    pub fn model_count(&self) -> usize {
        let mut keys: BTreeSet<&str> = self.snapshot.keys().map(String::as_str).collect();
        for key in self.pins.keys().chain(self.overrides.keys()) {
            keys.insert(key.as_str());
        }
        keys.len()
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
        let price = self.price(model)?;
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
        assert_eq!(table.pinned_count(), 6);
        assert!(table.snapshot_model_count() >= 5000);
        assert!(table.model_count() >= 5000);
        assert_eq!(table.source(), "embedded");
        assert_eq!(table.last_updated_ms(), Some(EMBEDDED_SNAPSHOT_UPDATED_MS));
        assert_eq!(table.snapshot_error(), None);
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
        assert_eq!(missing.pinned_count(), 6);
        assert_eq!(missing.source(), "embedded");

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

    #[test]
    fn legacy_local_model_prices_are_unchanged() {
        let table = PriceTable::embedded();
        let expected = [
            ("deepseek-v4.1-flash", 0.3, 1.2, 0.006),
            ("deepseek-flash", 0.15, 0.6, 0.003),
            ("deepseek-v4-flash", 0.15, 0.6, 0.003),
            ("deepseek-v4-flash-vision-exp", 0.15, 0.6, 0.003),
            ("mimo-v2.5-pro", 0.8571, 1.7143, 0.0071),
            ("beam", 0.25, 1.0, 0.05),
        ];
        for (model, input, output, cache_read) in expected {
            let price = table
                .price(model)
                .unwrap_or_else(|| panic!("缺少钉值 {model}"));
            close(price.input, input);
            close(price.output, output);
            close(price.cache_read_price(), cache_read);
            close(price.cache_write_price(), input);
        }
        for model in [
            "deepseek-v4.1-flash-eco",
            "deepseek-v4.1-flash:cloud",
            "deepseek-v4.1-flash-expires-on-0910",
        ] {
            assert_eq!(table.cost(model, &usage(1, 1, 1, 0)), None, "{model}");
            assert!(!table.contains(model), "{model}");
        }
    }

    #[test]
    fn embedded_snapshot_prices_three_non_local_models() {
        let table = PriceTable::embedded();
        let gpt = table
            .cost("gpt-5", &usage(1_000_000, 1_000_000, 1_000_000, 0))
            .expect("gpt-5 应能定价");
        close(gpt.input, 1.25);
        close(gpt.output, 10.0);
        close(gpt.cache_read, 0.125);
        close(gpt.total, 11.375);
        close(gpt.cache_saved, 1.125);

        let gemini = table
            .cost("gemini-2.5-pro", &usage(1_000_000, 1_000_000, 1_000_000, 0))
            .expect("gemini-2.5-pro 应能定价");
        close(gemini.total, 11.375);

        let claude = table
            .cost(
                "claude-sonnet-4-5",
                &usage(1_000_000, 1_000_000, 1_000_000, 1_000_000),
            )
            .expect("claude-sonnet-4-5 应能定价");
        close(claude.input, 3.0);
        close(claude.output, 15.0);
        close(claude.cache_read, 0.3);
        close(claude.cache_write, 3.75);
        close(claude.total, 22.05);

        // 模型 id 归一 / 前缀 / 后缀
        close(table.price("GPT-5").unwrap().input, 1.25);
        close(table.price("models/gemini-2.5-pro").unwrap().input, 1.25);
        close(
            table
                .price("openrouter/anthropic/claude-sonnet-4-5")
                .unwrap()
                .input,
            3.0,
        );
        // 钉值优先于快照：裸 id 取旧口径；带前缀的未知 id 仍可后缀命中快照
        close(table.price("mimo-v2.5-pro").unwrap().input, 0.8571);
        assert!(table.price("xiaomimimo/mimo-v2.5-pro").is_some());
        assert_eq!(
            table.price("gpt-5").unwrap().provider.as_deref(),
            Some("openai")
        );
    }

    #[test]
    fn override_beats_cache_and_cache_beats_embedded_but_pins_win() {
        let cache = r#"{
            "gpt-5":{"input_cost_per_token":2e-6,"output_cost_per_token":1e-5,"litellm_provider":"openai"},
            "deepseek-flash":{"input_cost_per_token":9e-6,"output_cost_per_token":1e-5,"litellm_provider":"deepseek"},
            "brand-new-model":{"input_cost_per_token":1e-6,"output_cost_per_token":2e-6}
        }"#;
        let table = PriceTable::load_layers(None, Some((cache, 1234)));
        assert_eq!(table.source(), "cache");
        assert_eq!(table.last_updated_ms(), Some(1234));
        close(table.price("gpt-5").unwrap().input, 2.0);
        close(table.price("brand-new-model").unwrap().input, 1.0);
        // 本机钉值不受远端快照改写（旧成本不变）
        close(table.price("deepseek-flash").unwrap().input, 0.15);

        let override_path = temp_path("priority");
        std::fs::write(
            &override_path,
            r#"{"models":{"gpt-5":{"input":7.0,"output":8.0}}}"#,
        )
        .unwrap();
        let overridden = PriceTable::load_layers(Some(&override_path), Some((cache, 1234)));
        close(overridden.price("gpt-5").unwrap().input, 7.0);
        assert!(overridden.overridden().contains("gpt-5"));
        let _ = std::fs::remove_file(&override_path);
    }

    #[test]
    fn invalid_cached_snapshot_falls_back_to_embedded() {
        let table = PriceTable::load_layers(None, Some(("{broken", 99)));
        assert_eq!(table.source(), "embedded");
        assert!(table.snapshot_error().is_some());
        assert_eq!(table.last_updated_ms(), Some(EMBEDDED_SNAPSHOT_UPDATED_MS));
        close(table.price("gpt-5").unwrap().input, 1.25);
    }
}
