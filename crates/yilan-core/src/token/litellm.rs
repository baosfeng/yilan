//! LiteLLM 全量价目快照：解析、模型 id 归一、前缀 / 后缀查表（纯函数）。
//!
//! 快照字段是 per-token 美元价，这里统一换算成「USD / 百万 token」，与 `ModelPrice` 同义。
//! 查表规则：精确 → 逐段去前缀 → 后缀索引（厂商直营 provider 优先 → 层级少 → 键短 → 字典序）。

use std::collections::BTreeMap;
use std::io::Read;

use super::cost::ModelPrice;

/// 上游地址（运行时刷新用）。
pub const SNAPSHOT_URL: &str =
    "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
/// 内嵌快照抓取时间（UTC epoch ms）：2026-12-16，来自本机 ccusage HTTP 缓存的真实快照。
pub const EMBEDDED_CAPTURED_MS: i64 = 1_797_425_593_016;
/// 快照缓存有效期：24 小时。
pub const SNAPSHOT_TTL_MS: i64 = 24 * 60 * 60 * 1000;

const MILLION: f64 = 1_000_000.0;
/// 厂商直营 provider 优先级（后缀 / 多 provider 歧义时的第一排序键）。
const PREFERRED_PROVIDERS: [&str; 9] = [
    "openai",
    "anthropic",
    "gemini",
    "deepseek",
    "dashscope",
    "xai",
    "mistral",
    "cohere",
    "groq",
];

/// 模型 id 归一：trim、小写、去掉开头 `models/`。
pub fn normalize_model(model: &str) -> String {
    let lowered = model.trim().to_lowercase();
    let without_models = lowered.strip_prefix("models/").unwrap_or(&lowered);
    without_models.to_string()
}

/// 解析后的快照索引。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// 归一（小写）完整键 → 价目。
    models: BTreeMap<String, ModelPrice>,
    /// 归一后缀 → 选中的完整键。
    suffix: BTreeMap<String, String>,
}

impl Snapshot {
    /// 解析 LiteLLM 原始 JSON（或仓库内精简后的同构 JSON）。
    pub fn parse(raw: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(raw).map_err(|err| format!("定价快照解析失败：{err}"))?;
        let object = value
            .as_object()
            .ok_or_else(|| "定价快照不是 JSON 对象".to_string())?;
        let mut models = BTreeMap::new();
        for (id, entry) in object {
            if id == "sample_spec" {
                continue;
            }
            let Some(entry) = entry.as_object() else {
                continue;
            };
            let Some(input) = entry.get("input_cost_per_token").and_then(|v| v.as_f64()) else {
                continue;
            };
            let Some(output) = entry.get("output_cost_per_token").and_then(|v| v.as_f64()) else {
                continue;
            };
            if !input.is_finite() || !output.is_finite() || input < 0.0 || output < 0.0 {
                continue;
            }
            let cache_read = price_field(entry, "cache_read_input_token_cost");
            let cache_write = price_field(entry, "cache_creation_input_token_cost");
            let provider = entry
                .get("litellm_provider")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let key = normalize_model(id);
            if key.is_empty() {
                continue;
            }
            models.insert(
                key,
                ModelPrice {
                    provider,
                    input: input * MILLION,
                    output: output * MILLION,
                    cache_read,
                    cache_write,
                },
            );
        }
        if models.is_empty() {
            return Err("定价快照里没有可用价目".to_string());
        }
        Ok(Self::from_models(models))
    }

    /// 解压并解析内嵌的 gzip 精简快照。
    pub fn from_gz(bytes: &[u8]) -> Result<Self, String> {
        let mut decoder = flate2::read::GzDecoder::new(bytes);
        let mut raw = String::new();
        decoder
            .read_to_string(&mut raw)
            .map_err(|err| format!("内嵌定价快照解压失败：{err}"))?;
        Self::parse(&raw)
    }

    fn from_models(models: BTreeMap<String, ModelPrice>) -> Self {
        let mut suffix: BTreeMap<String, String> = BTreeMap::new();
        for full in models.keys() {
            let parts: Vec<&str> = full.split('/').collect();
            for start in 0..parts.len() {
                let key = parts[start..].join("/");
                match suffix.get(&key) {
                    Some(existing) if !prefer(full, existing, &models) => {}
                    _ => {
                        suffix.insert(key, full.clone());
                    }
                }
            }
        }
        Self { models, suffix }
    }

    pub fn len(&self) -> usize {
        self.models.len()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.models.keys()
    }

    pub fn contains_key(&self, normalized: &str) -> bool {
        self.models.contains_key(normalized)
    }

    /// 按归一后的 id 查表：精确 → 逐段去前缀 → 后缀索引。
    pub fn get(&self, normalized: &str) -> Option<&ModelPrice> {
        if let Some(price) = self.models.get(normalized) {
            return Some(price);
        }
        let mut rest = normalized;
        while let Some(position) = rest.find('/') {
            rest = &rest[position + 1..];
            if let Some(price) = self.models.get(rest) {
                return Some(price);
            }
            if let Some(full) = self.suffix.get(rest) {
                if let Some(price) = self.models.get(full) {
                    return Some(price);
                }
            }
        }
        self.suffix
            .get(normalized)
            .and_then(|full| self.models.get(full))
    }
}

fn price_field(entry: &serde_json::Map<String, serde_json::Value>, name: &str) -> Option<f64> {
    entry
        .get(name)
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v * MILLION)
}

/// `candidate` 是否比 `current` 更适合作为同一后缀的代表。
fn prefer(candidate: &str, current: &str, models: &BTreeMap<String, ModelPrice>) -> bool {
    fn tier(key: &str, models: &BTreeMap<String, ModelPrice>) -> u8 {
        let provider = models
            .get(key)
            .and_then(|price| price.provider.as_deref())
            .unwrap_or("");
        if PREFERRED_PROVIDERS.contains(&provider) {
            0
        } else {
            1
        }
    }
    let left = (
        tier(candidate, models),
        candidate.matches('/').count(),
        candidate.len(),
    );
    let right = (
        tier(current, models),
        current.matches('/').count(),
        current.len(),
    );
    match left.cmp(&right) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => candidate < current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_lowercases_and_strips_models_prefix() {
        assert_eq!(normalize_model("  Models/GPT-5 "), "gpt-5");
        assert_eq!(normalize_model("openai/GPT-5"), "openai/gpt-5");
        assert_eq!(normalize_model("claude-sonnet-4-5"), "claude-sonnet-4-5");
    }

    #[test]
    fn prefix_and_suffix_lookup_are_deterministic() {
        let raw = r#"{
          "gpt-5": {"input_cost_per_token": 1.25e-6, "output_cost_per_token": 1e-5, "litellm_provider": "openai"},
          "azure/gpt-5": {"input_cost_per_token": 2e-6, "output_cost_per_token": 1e-5, "litellm_provider": "azure"},
          "novita/xiaomimimo/mimo-v2.5-pro": {"input_cost_per_token": 5.22e-7, "output_cost_per_token": 1.044e-6, "litellm_provider": "novita"},
          "coralbricks/deepseek-v4.1-flash": {"input_cost_per_token": 1e-8, "output_cost_per_token": 1.2e-6, "litellm_provider": "coralbricks"},
          "dashscope/deepseek-v4.1-flash": {"input_cost_per_token": 3e-7, "output_cost_per_token": 1.2e-6, "litellm_provider": "dashscope"}
        }"#;
        let snapshot = Snapshot::parse(raw).unwrap();
        assert_eq!(snapshot.len(), 5);
        assert!((snapshot.get("gpt-5").unwrap().input - 1.25).abs() < 1e-9);
        // 带前缀的查询逐段剥离 → 命中裸条目
        assert!((snapshot.get("openrouter/openai/gpt-5").unwrap().input - 1.25).abs() < 1e-9);
        // 裸查询无精确条目 → 后缀索引：dashscope 直营优先于 coralbricks
        assert!((snapshot.get("deepseek-v4.1-flash").unwrap().input - 0.3).abs() < 1e-9);
        // 多级前缀仍可后缀命中唯一候选
        assert!((snapshot.get("mimo-v2.5-pro").unwrap().input - 0.522).abs() < 1e-9);
        assert!(snapshot.get("no-such-model").is_none());
    }

    #[test]
    fn invalid_entries_are_ignored_and_empty_snapshot_is_error() {
        let raw = r#"{
          "sample_spec": {"input_cost_per_token": 1e-6, "output_cost_per_token": 1e-5},
          "no-output": {"input_cost_per_token": 1e-6},
          "negative": {"input_cost_per_token": -1e-6, "output_cost_per_token": 1e-5},
          "empty-text": {"input_cost_per_token": "x", "output_cost_per_token": 1e-5},
          "zero-cache": {"input_cost_per_token": 1e-6, "output_cost_per_token": 2e-6, "cache_read_input_token_cost": 0.0}
        }"#;
        let snapshot = Snapshot::parse(raw).unwrap();
        assert_eq!(snapshot.len(), 1);
        let zero = snapshot.get("zero-cache").unwrap();
        assert_eq!(zero.cache_read, Some(0.0));
        assert_eq!(zero.cache_write, None);
        assert!(Snapshot::parse("[1,2]").is_err());
        assert!(Snapshot::parse("{\"sample_spec\":{}}").is_err());
        assert!(Snapshot::parse("not json").is_err());
    }
}
