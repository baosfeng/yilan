//! 数据源维度：DSH / Claude Code / Codex / OpenCode。
//!
//! 存储层（`yilan-store`）的 `token_event` 没有 `source` 列且本任务不修改它，
//! 因此非 DSH 来源在入库时把来源编码进 `provider`：`@<source>/<provider>`
//! （如 `@claude-code/anthropic`）；DSH 旧数据 provider 原样，默认归 `dsh`。
//! 所有读取方必须经 [`provider_of`] 取真实 provider、经 [`source_of`] 取来源。
//! 编码/解码集中在本文，后端聚合、CLI 与前端均复用同一口径。

use serde::{Deserialize, Serialize};

use crate::token::model::{TokenEvent, TokenTotals};

/// 一个已接入的数据源。新增来源时同时改 [`TokenSource::ALL`] 与解析器。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TokenSource {
    #[default]
    Dsh,
    ClaudeCode,
    Codex,
    OpenCode,
    Gemini,
    Copilot,
    OpenClaw,
}

impl TokenSource {
    pub const ALL: [TokenSource; 7] = [
        TokenSource::Dsh,
        TokenSource::ClaudeCode,
        TokenSource::Codex,
        TokenSource::OpenCode,
        TokenSource::Gemini,
        TokenSource::Copilot,
        TokenSource::OpenClaw,
    ];

    /// 稳定的机器 id（快照 / CLI / 前端筛选参数）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dsh => "dsh",
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Gemini => "gemini",
            Self::Copilot => "copilot",
            Self::OpenClaw => "openclaw",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dsh => "DSH",
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
            Self::Gemini => "Gemini CLI",
            Self::Copilot => "GitHub Copilot CLI",
            Self::OpenClaw => "OpenClaw",
        }
    }

    /// 严格解析：不认识的 id 返回 `None`（白名单）。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dsh" => Some(Self::Dsh),
            "claude-code" | "claude_code" | "claudecode" | "claude" => Some(Self::ClaudeCode),
            "codex" => Some(Self::Codex),
            "opencode" | "open-code" => Some(Self::OpenCode),
            "gemini" | "gemini-cli" | "gemini_cli" => Some(Self::Gemini),
            "copilot" | "copilot-cli" | "github-copilot" | "github-copilot-cli" => {
                Some(Self::Copilot)
            }
            "openclaw" | "open-claw" => Some(Self::OpenClaw),
            _ => None,
        }
    }

    /// 快照 / 命令的筛选参数：`None` / 空 / `all` = 全部；未知值也回落全部（不报错）。
    pub fn parse_filter(raw: Option<&str>) -> Option<Self> {
        let raw = raw?.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("all") {
            return None;
        }
        Self::parse(raw)
    }

    /// 把来源编码进 provider：DSH 保持原样（兼容旧库），其它来源加 `@source/` 前缀。
    pub fn tagged_provider(self, provider: &str) -> String {
        let provider = provider.trim();
        let provider = if provider.is_empty() {
            crate::token::model::UNKNOWN_PROVIDER
        } else {
            provider
        };
        match self {
            Self::Dsh => provider.to_string(),
            other => format!("@{}/{}", other.as_str(), provider),
        }
    }
}

pub fn source_label(id: &str) -> &'static str {
    TokenSource::parse(id)
        .map(TokenSource::label)
        .unwrap_or("—")
}

/// 解码 `provider`：认识的前缀 → (来源, 真 provider)；否则 (DSH, 原样)。
pub fn split_provider(raw: &str) -> (TokenSource, &str) {
    let Some(rest) = raw.strip_prefix('@') else {
        return (TokenSource::Dsh, raw);
    };
    let Some((source, provider)) = rest.split_once('/') else {
        return (TokenSource::Dsh, raw);
    };
    match TokenSource::parse(source) {
        Some(TokenSource::Dsh) | None => (TokenSource::Dsh, raw),
        Some(found) => (found, provider),
    }
}

pub fn source_of(event: &TokenEvent) -> TokenSource {
    split_provider(&event.provider).0
}

/// 事件展示 / 聚合用的真实 provider（去掉来源标签）。
pub fn provider_of(event: &TokenEvent) -> &str {
    split_provider(&event.provider).1
}

/// 快照里的来源汇总行（窗口内该来源的合计，按 token 总量降序）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenSourceRow {
    pub source: String,
    pub label: String,
    pub totals: TokenTotals,
    pub sessions: u64,
    /// 该来源已定价事件的金额；全部未定价 → `None`（不按 0 报）。
    pub cost: Option<f64>,
    /// 该来源未命中定价表的事件数。
    pub unpriced_requests: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::model::TokenUsage;

    fn event(provider: &str) -> TokenEvent {
        TokenEvent {
            session_id: "s".to_string(),
            cwd: "/w".to_string(),
            provider: provider.to_string(),
            model: "m".to_string(),
            ts_ms: 1,
            usage: TokenUsage::default(),
        }
    }

    #[test]
    fn dsh_legacy_provider_keeps_raw_and_reads_as_dsh() {
        let legacy = event("deepseek-account");
        assert_eq!(source_of(&legacy), TokenSource::Dsh);
        assert_eq!(provider_of(&legacy), "deepseek-account");
        assert_eq!(
            TokenSource::Dsh.tagged_provider("deepseek-account"),
            "deepseek-account"
        );
    }

    #[test]
    fn non_dsh_sources_round_trip_through_provider_tag() {
        for source in TokenSource::ALL
            .into_iter()
            .filter(|source| *source != TokenSource::Dsh)
        {
            let tagged = source.tagged_provider("anthropic");
            assert!(tagged.starts_with('@'));
            let decoded = event(&tagged);
            assert_eq!(source_of(&decoded), source);
            assert_eq!(provider_of(&decoded), "anthropic");
        }
    }

    #[test]
    fn unknown_prefix_is_treated_as_dsh_provider() {
        let raw = event("@not-a-source/anthropic");
        assert_eq!(source_of(&raw), TokenSource::Dsh);
        assert_eq!(provider_of(&raw), "@not-a-source/anthropic");
        let at_only = event("@weird");
        assert_eq!(source_of(&at_only), TokenSource::Dsh);
        // provider 自身含 @（邮箱 / npm scope / 路径中的 @）不被误拆。
        for raw in [
            "team@example.com",
            "@scope/pkg",
            "openrouter/@anthropic",
            "ollama@home",
        ] {
            let item = event(raw);
            assert_eq!(source_of(&item), TokenSource::Dsh, "{raw} 应归 dsh");
            assert_eq!(provider_of(&item), raw, "{raw} 应原样保留");
        }
        // 保留命名空间 `@claude-code/` 是唯一带语义的前缀；其它已知 source 前缀同理。
        assert_eq!(source_of(&event("@codex/openai")), TokenSource::Codex);
    }

    #[test]
    fn filter_accepts_all_and_rejects_unknown() {
        assert_eq!(TokenSource::parse_filter(None), None);
        assert_eq!(TokenSource::parse_filter(Some("all")), None);
        assert_eq!(TokenSource::parse_filter(Some("  ")), None);
        assert_eq!(TokenSource::parse_filter(Some("nope")), None);
        assert_eq!(
            TokenSource::parse_filter(Some("Claude-Code")),
            Some(TokenSource::ClaudeCode)
        );
        assert_eq!(source_label("codex"), "Codex");
        assert_eq!(source_label("nope"), "—");
    }

    #[test]
    fn empty_provider_falls_back_to_unknown() {
        assert_eq!(TokenSource::Codex.tagged_provider("  "), "@codex/unknown");
        assert_eq!(TokenSource::Dsh.tagged_provider(""), "unknown");
    }
}
