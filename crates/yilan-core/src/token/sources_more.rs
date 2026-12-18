//! M16.4 新增三源的纯解析器：Gemini CLI / GitHub Copilot CLI / OpenClaw。
//!
//! 口径对齐 ccusage `rust/adapters/{gemini,copilot,openclaw}`（2026-12-18 main）；只实现
//! 最小可验证子集（详见 `docs/m16/m164-token-sources.md` §3）：
//! - Gemini：`~/.gemini/tmp/**/*.{json,jsonl}`；JSONL 的 `type=="gemini"` 逐条记录，
//!   或整文件 JSON 的 `messages[]` / 单记录 / `stats` 汇总。
//! - Copilot：`~/.copilot/session-state/<id>/events.jsonl` 的 `session.usage_record` 收据。
//! - OpenClaw：`~/.openclaw/**/*.jsonl` 的 `model_change` 与 `message(role=assistant, usage)`。
//!
//! 坏行只计数不中断；不产生假 0 事件；缺 cwd 留空、缺 model 用 fallback，不编造。

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::token::model::{content_key, TokenEvent, TokenUsage, FALLBACK_MODEL, UNKNOWN_PROVIDER};
use crate::token::source::TokenSource;
use crate::token::sources::{parse_iso8601_ms, parse_json, str_field, u64_field, SourceParseStats};

/// epoch 毫秒（数字）或 ISO-8601 字符串（含数字字符串）。
fn ts_from_value(value: Option<&Value>) -> Option<i64> {
    let ts = match value? {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|v| v.round() as i64)),
        Value::String(text) => {
            let text = text.trim();
            text.parse::<i64>().ok().or_else(|| parse_iso8601_ms(text))
        }
        _ => None,
    };
    ts.filter(|ts| *ts > 0)
}

// ---------------------------------------------------------------------------
// Gemini CLI
// ---------------------------------------------------------------------------

const GEMINI_INPUT_KEYS: &[&str] = &["input", "prompt", "input_tokens", "prompt_tokens"];
const GEMINI_OUTPUT_KEYS: &[&str] = &["output", "candidates", "output_tokens", "candidates_tokens"];
const GEMINI_CACHED_KEYS: &[&str] = &["cached", "cached_tokens"];
const GEMINI_THOUGHTS_KEYS: &[&str] = &[
    "thoughts",
    "reasoning",
    "thoughts_tokens",
    "reasoning_tokens",
];
const GEMINI_TOOL_KEYS: &[&str] = &["tool", "tool_tokens"];
const GEMINI_TOTAL_KEYS: &[&str] = &["total", "total_tokens"];

#[derive(Clone, Copy, Debug)]
struct GeminiTokens {
    input: u64,
    output: u64,
    cached: u64,
    thoughts: u64,
    tool: u64,
    total: Option<u64>,
}

fn number_u64(value: &Value) -> Option<u64> {
    if let Some(integer) = value.as_u64() {
        return Some(integer);
    }
    let float = value.as_f64()?;
    if !float.is_finite() {
        return None;
    }
    Some(float.max(0.0).trunc() as u64)
}

fn token_number(record: &Value, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|key| record.get(*key).and_then(number_u64))
        .unwrap_or(0)
}

fn parse_gemini_tokens(value: Option<&Value>) -> Option<GeminiTokens> {
    let record = value?;
    record.as_object()?;
    let tokens = GeminiTokens {
        input: token_number(record, GEMINI_INPUT_KEYS),
        output: token_number(record, GEMINI_OUTPUT_KEYS),
        cached: token_number(record, GEMINI_CACHED_KEYS),
        thoughts: token_number(record, GEMINI_THOUGHTS_KEYS),
        tool: token_number(record, GEMINI_TOOL_KEYS),
        total: GEMINI_TOTAL_KEYS
            .iter()
            .find_map(|key| record.get(*key).and_then(number_u64)),
    };
    // 与 ccusage 的 checked_add 一致：溢出视为不可表示，跳过该记录。
    tokens
        .input
        .checked_add(tokens.output)?
        .checked_add(tokens.cached)?
        .checked_add(tokens.thoughts)?
        .checked_add(tokens.tool)?;
    Some(tokens)
}

/// `direct` = 逐条记录（`type=="gemini"` / messages），用 ccusage `normalize_session_input`；
/// 其余（stats 汇总）用 `subtract_cached_overlap_tokens`。两路都把 tool 并入输入；
/// 本项目无 reasoning 桶，thoughts 并入 output（见契约 §3.1）。
fn gemini_usage(tokens: &GeminiTokens, direct: bool) -> TokenUsage {
    let (input_without_cache, cache_read) = if direct {
        let inclusive = tokens
            .input
            .saturating_add(tokens.output)
            .saturating_add(tokens.thoughts)
            .saturating_add(tokens.tool);
        let exclusive = inclusive.saturating_add(tokens.cached);
        if tokens.cached > 0 && tokens.total == Some(inclusive) && tokens.total != Some(exclusive) {
            let cached_portion = tokens.input.min(tokens.cached);
            (tokens.input.saturating_sub(cached_portion), tokens.cached)
        } else {
            (tokens.input, tokens.cached)
        }
    } else {
        let cached_portion = tokens.input.min(tokens.cached);
        (tokens.input.saturating_sub(cached_portion), tokens.cached)
    };
    TokenUsage {
        uncached_in: input_without_cache.saturating_add(tokens.tool),
        output: tokens.output.saturating_add(tokens.thoughts),
        cache_read,
        cache_write: 0,
    }
}

fn gemini_event(
    tokens: &GeminiTokens,
    direct: bool,
    session_id: &str,
    provider: &str,
    model: &str,
    ts_ms: i64,
) -> Option<TokenEvent> {
    let usage = gemini_usage(tokens, direct);
    if usage.total() == 0 || model.trim().is_empty() {
        return None;
    }
    Some(TokenEvent {
        session_id: session_id.to_string(),
        cwd: String::new(),
        provider: provider.to_string(),
        model: model.to_string(),
        ts_ms,
        usage,
    })
}

/// Gemini CLI JSONL 流式解析器（`~/.gemini/tmp/**/*.jsonl`）。
#[derive(Debug)]
pub struct GeminiParser {
    session_id: String,
    current_model: Option<String>,
    events: Vec<TokenEvent>,
    /// record id → events 下标；同 id 后一条原位替换（ccusage 同口径）。
    by_id: HashMap<String, usize>,
    stats: SourceParseStats,
}

impl GeminiParser {
    pub fn new(fallback_session_id: &str) -> Self {
        Self {
            session_id: fallback_session_id.to_string(),
            current_model: None,
            events: Vec::new(),
            by_id: HashMap::new(),
            stats: SourceParseStats::default(),
        }
    }

    pub fn feed_line(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.stats.lines = self.stats.lines.saturating_add(1);
        let value = match parse_json(line) {
            Ok(value) => value,
            Err(()) => {
                self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
                return;
            }
        };
        if let Some(id) = str_field(&value, "sessionId").or_else(|| str_field(&value, "session_id"))
        {
            self.session_id = id.to_string();
        }
        if let Some(model) = str_field(&value, "model") {
            self.current_model = Some(model.to_string());
        }
        if value.get("type").and_then(Value::as_str) != Some("gemini") {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(tokens) = parse_gemini_tokens(value.get("tokens")) else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        let Some(model) = str_field(&value, "model")
            .map(str::to_string)
            .or_else(|| self.current_model.clone())
        else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        let Some(ts_ms) = ts_from_value(value.get("timestamp"))
            .or_else(|| ts_from_value(value.get("created_at")))
        else {
            self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
            return;
        };
        let provider = TokenSource::Gemini.tagged_provider("google");
        let Some(event) = gemini_event(&tokens, true, &self.session_id, &provider, &model, ts_ms)
        else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        if let Some(id) = str_field(&value, "id") {
            if let Some(&index) = self.by_id.get(id) {
                self.events[index] = event;
                self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                return;
            }
            self.by_id.insert(id.to_string(), self.events.len());
        }
        self.events.push(event);
    }

    pub fn into_parts(mut self) -> (Vec<TokenEvent>, SourceParseStats) {
        self.stats.events = self.events.len() as u64;
        (self.events, self.stats)
    }
}

/// 解析整文件 Gemini JSON（`messages[]` / 单记录 `type=="gemini"` / `stats` 汇总）。
/// `mtime_ms` 是文件修改时间（整文件 JSON 缺时间时的 fallback，与 ccusage 一致）。
pub fn parse_gemini_document(
    text: &str,
    fallback_session_id: &str,
    mtime_ms: i64,
) -> (Vec<TokenEvent>, SourceParseStats) {
    let mut stats = SourceParseStats {
        lines: 1,
        ..SourceParseStats::default()
    };
    let value = match parse_json(text) {
        Ok(value) => value,
        Err(()) => {
            stats.bad_lines = 1;
            return (Vec::new(), stats);
        }
    };
    let session_id = str_field(&value, "sessionId")
        .or_else(|| str_field(&value, "session_id"))
        .unwrap_or(fallback_session_id)
        .to_string();
    let provider = TokenSource::Gemini.tagged_provider("google");
    let mtime = (mtime_ms > 0).then_some(mtime_ms);
    let mut events = Vec::new();
    if let Some(messages) = value.get("messages").and_then(Value::as_array) {
        let session_ts = ts_from_value(value.get("startTime"))
            .or_else(|| ts_from_value(value.get("lastUpdated")))
            .or(mtime);
        for message in messages {
            if message.get("type").and_then(Value::as_str) != Some("gemini") {
                stats.skipped_lines = stats.skipped_lines.saturating_add(1);
                continue;
            }
            let Some(tokens) = parse_gemini_tokens(message.get("tokens")) else {
                stats.skipped_lines = stats.skipped_lines.saturating_add(1);
                continue;
            };
            let Some(model) = str_field(message, "model") else {
                stats.skipped_lines = stats.skipped_lines.saturating_add(1);
                continue;
            };
            let ts = ts_from_value(message.get("timestamp"))
                .or_else(|| ts_from_value(message.get("created_at")))
                .or(session_ts);
            let Some(ts) = ts else {
                stats.bad_lines = stats.bad_lines.saturating_add(1);
                continue;
            };
            match gemini_event(&tokens, true, &session_id, &provider, model, ts) {
                Some(event) => events.push(event),
                None => stats.skipped_lines = stats.skipped_lines.saturating_add(1),
            }
        }
    } else if value.get("type").and_then(Value::as_str) == Some("gemini") {
        let Some(tokens) = parse_gemini_tokens(value.get("tokens")) else {
            stats.skipped_lines = 1;
            stats.events = 0;
            return (Vec::new(), stats);
        };
        let Some(model) = str_field(&value, "model") else {
            stats.skipped_lines = 1;
            return (Vec::new(), stats);
        };
        let ts = ts_from_value(value.get("timestamp"))
            .or_else(|| ts_from_value(value.get("created_at")))
            .or(mtime);
        match ts {
            Some(ts) => {
                if let Some(event) = gemini_event(&tokens, true, &session_id, &provider, model, ts)
                {
                    events.push(event);
                } else {
                    stats.skipped_lines = 1;
                }
            }
            None => stats.bad_lines = 1,
        }
    } else {
        let stats_value = value
            .get("stats")
            .or_else(|| value.get("result").and_then(|result| result.get("stats")));
        let ts = ts_from_value(value.get("timestamp"))
            .or_else(|| ts_from_value(value.get("created_at")))
            .or(mtime);
        let mut push = |tokens: &GeminiTokens, model: &str| {
            let Some(ts) = ts else {
                stats.bad_lines = stats.bad_lines.saturating_add(1);
                return;
            };
            match gemini_event(tokens, false, &session_id, &provider, model, ts) {
                Some(event) => events.push(event),
                None => stats.skipped_lines = stats.skipped_lines.saturating_add(1),
            }
        };
        let mut found = false;
        if let Some(models) = stats_value
            .and_then(|stats| stats.get("models"))
            .and_then(Value::as_object)
        {
            for (model, data) in models {
                if let Some(tokens) = parse_gemini_tokens(data.get("tokens")) {
                    found = true;
                    push(&tokens, model);
                }
            }
        }
        if !found {
            if let Some(tokens) = stats_value.and_then(|stats| parse_gemini_tokens(Some(stats))) {
                let model = str_field(&value, "model").unwrap_or(FALLBACK_MODEL);
                push(&tokens, model);
            } else {
                stats.skipped_lines = stats.skipped_lines.saturating_add(1);
            }
        }
    }
    stats.events = events.len() as u64;
    (events, stats)
}

// ---------------------------------------------------------------------------
// GitHub Copilot CLI
// ---------------------------------------------------------------------------

/// ccusage `normalize_copilot_model`：去掉内部后缀 `-1m` / `-1m-internal`。
fn normalize_copilot_model(model: &str) -> &str {
    let model = model.trim();
    model
        .strip_suffix("-1m-internal")
        .or_else(|| model.strip_suffix("-1m"))
        .unwrap_or(model)
}

/// Copilot CLI `session-state/<id>/events.jsonl` 流式解析器（仅 `session.usage_record` 收据）。
#[derive(Debug)]
pub struct CopilotParser {
    fallback_session_id: String,
    events: Vec<TokenEvent>,
    /// 收据去重键：accounting(sourceSessionId, sequence) 优先，否则事件 id，最后行号。
    seen: HashSet<String>,
    stats: SourceParseStats,
}

impl CopilotParser {
    pub fn new(fallback_session_id: &str) -> Self {
        Self {
            fallback_session_id: fallback_session_id.to_string(),
            events: Vec::new(),
            seen: HashSet::new(),
            stats: SourceParseStats::default(),
        }
    }

    pub fn feed_line(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.stats.lines = self.stats.lines.saturating_add(1);
        let value = match parse_json(line) {
            Ok(value) => value,
            Err(()) => {
                self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
                return;
            }
        };
        if value.get("type").and_then(Value::as_str) != Some("session.usage_record") {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(usage_value) = value
            .get("data")
            .and_then(|data| data.get("usage"))
            .filter(|usage| usage.is_object())
        else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        let raw_model = str_field(usage_value, "model").unwrap_or("");
        let model = normalize_copilot_model(raw_model);
        if model.is_empty() {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(ts_ms) = ts_from_value(value.get("timestamp")) else {
            self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
            return;
        };
        let input = u64_field(usage_value, "inputTokens");
        let cache_read = u64_field(usage_value, "cacheReadTokens");
        let cache_write = u64_field(usage_value, "cacheWriteTokens");
        let usage = TokenUsage {
            // Copilot 的 inputTokens 含缓存读写；ccusage 只报未缓存余量。
            uncached_in: input.saturating_sub(cache_read.saturating_add(cache_write)),
            // session-state 的 reasoningTokens 已包含在 outputTokens 内，不再另加。
            output: u64_field(usage_value, "outputTokens"),
            cache_read,
            cache_write,
        };
        if usage.total() == 0 {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let accounting = usage_value.get("accounting");
        let source_session = accounting
            .and_then(|acct| str_field(acct, "sourceSessionId"))
            .map(str::to_string);
        let sequence = accounting
            .map(|acct| u64_field(acct, "sequence"))
            .unwrap_or(0);
        let key = match (&source_session, sequence) {
            (Some(source), seq) if seq > 0 => format!("acct:{source}:{seq}"),
            _ => match str_field(&value, "id") {
                Some(id) => format!("id:{id}"),
                None => format!("line:{}", self.stats.lines),
            },
        };
        if !self.seen.insert(key) {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        self.events.push(TokenEvent {
            session_id: source_session.unwrap_or_else(|| self.fallback_session_id.clone()),
            cwd: String::new(),
            provider: TokenSource::Copilot.tagged_provider("github"),
            model: model.to_string(),
            ts_ms,
            usage,
        });
    }

    pub fn into_parts(mut self) -> (Vec<TokenEvent>, SourceParseStats) {
        self.stats.events = self.events.len() as u64;
        (self.events, self.stats)
    }
}

// ---------------------------------------------------------------------------
// OpenClaw
// ---------------------------------------------------------------------------

/// OpenClaw `**/*.jsonl` 流式解析器：`model_change` 切换 model/provider，
/// `message`（assistant + usage）产事件。
#[derive(Debug)]
pub struct OpenClawParser {
    fallback_session_id: String,
    model: Option<String>,
    provider: Option<String>,
    events: Vec<TokenEvent>,
    seen_ids: HashSet<String>,
    seen_content: HashSet<String>,
    stats: SourceParseStats,
}

impl OpenClawParser {
    pub fn new(fallback_session_id: &str) -> Self {
        Self {
            fallback_session_id: fallback_session_id.to_string(),
            model: None,
            provider: None,
            events: Vec::new(),
            seen_ids: HashSet::new(),
            seen_content: HashSet::new(),
            stats: SourceParseStats::default(),
        }
    }

    fn set_model_source(&mut self, source: &Value) {
        if let Some(model) = str_field(source, "modelId").or_else(|| str_field(source, "model")) {
            self.model = Some(model.to_string());
        }
        if let Some(provider) = str_field(source, "provider") {
            self.provider = Some(provider.to_string());
        }
    }

    pub fn feed_line(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.stats.lines = self.stats.lines.saturating_add(1);
        let value = match parse_json(line) {
            Ok(value) => value,
            Err(()) => {
                self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
                return;
            }
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let is_model_change = kind == "model_change"
            || (kind == "custom"
                && value.get("customType").and_then(Value::as_str) == Some("model-snapshot"));
        if is_model_change {
            let source = value.get("data").unwrap_or(&value);
            self.set_model_source(source);
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        if kind != "message" {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(message) = value.get("message").filter(|message| message.is_object()) else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        if message.get("role").and_then(Value::as_str) != Some("assistant") {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(usage_value) = message.get("usage").filter(|usage| usage.is_object()) else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        let usage = TokenUsage {
            uncached_in: u64_field(usage_value, "input"),
            output: u64_field(usage_value, "output"),
            cache_read: u64_field(usage_value, "cacheRead"),
            cache_write: u64_field(usage_value, "cacheWrite"),
        };
        let total_tokens = u64_field(usage_value, "totalTokens");
        if usage.total() == 0 && total_tokens == 0 {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(ts_ms) = ts_from_value(message.get("timestamp"))
            .or_else(|| ts_from_value(value.get("timestamp")))
        else {
            self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
            return;
        };
        let model = str_field(message, "modelId")
            .or_else(|| str_field(message, "model"))
            .map(str::to_string)
            .or_else(|| self.model.clone())
            .unwrap_or_else(|| FALLBACK_MODEL.to_string());
        let provider = str_field(message, "provider")
            .map(str::to_string)
            .or_else(|| self.provider.clone())
            .unwrap_or_else(|| UNKNOWN_PROVIDER.to_string());
        if let Some(id) = str_field(&value, "id") {
            if !self.seen_ids.insert(id.to_string()) {
                self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                return;
            }
        }
        let event = TokenEvent {
            session_id: self.fallback_session_id.clone(),
            cwd: String::new(),
            provider: TokenSource::OpenClaw.tagged_provider(&provider),
            model,
            ts_ms,
            usage,
        };
        if !self.seen_content.insert(content_key(&event)) {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        self.events.push(event);
    }

    pub fn into_parts(mut self) -> (Vec<TokenEvent>, SourceParseStats) {
        self.stats.events = self.events.len() as u64;
        (self.events, self.stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GEMINI_JSON: &str =
        include_str!("../../tests/fixtures/token/gemini/session-2026-12-13.json");
    const GEMINI_JSONL: &str =
        include_str!("../../tests/fixtures/token/gemini/session-2026-12-13.jsonl");
    const COPILOT_JSONL: &str = include_str!("../../tests/fixtures/token/copilot/events.jsonl");
    const OPENCLAW_JSONL: &str = include_str!("../../tests/fixtures/token/openclaw/abc.jsonl");

    fn feed_all<T>(mut parser: T, text: &str, feed: impl Fn(&mut T, &str)) -> T {
        for line in text.lines() {
            feed(&mut parser, line);
        }
        parser
    }

    #[test]
    fn gemini_jsonl_parses_records_dedupes_by_id_and_keeps_current_model() {
        let mut parser = GeminiParser::new("fallback");
        feed_all(&mut parser, GEMINI_JSONL, |parser, line| {
            parser.feed_line(line)
        });
        let (events, stats) = parser.into_parts();
        assert_eq!(events.len(), 2);
        assert_eq!(stats.bad_lines, 0);
        assert_eq!(stats.events, 2);
        assert_eq!(stats.skipped_lines, 2, "会话头 + 同 id 替换");
        let first = &events[0];
        assert_eq!(first.session_id, "gemini-sess-l");
        assert_eq!(first.provider, "@gemini/google");
        assert_eq!(first.model, "gemini-3-flash-preview");
        assert_eq!(
            first.ts_ms,
            parse_iso8601_ms("2026-12-13T13:00:10.000Z").unwrap()
        );
        // 同 id 的后一条替换：output 30 + thoughts 5 = 35，uncached 100-40+tool2 = 62。
        assert_eq!(first.usage.uncached_in, 62);
        assert_eq!(first.usage.output, 35);
        assert_eq!(first.usage.cache_read, 40);
        assert_eq!(first.usage.cache_write, 0);
        // g-2 缺 model / input / cached：沿用当前 model，只计 output 7。
        let second = &events[1];
        assert_eq!(second.model, "gemini-3-flash-preview");
        assert_eq!(second.usage.output, 7);
        assert_eq!(second.usage.uncached_in, 0);
        assert_eq!(second.usage.cache_read, 0);
    }

    #[test]
    fn gemini_json_document_parses_messages_and_normalizes_total() {
        let (events, stats) = parse_gemini_document(GEMINI_JSON, "fallback", 1_700_000_000_000);
        assert_eq!(events.len(), 2);
        assert_eq!(stats.events, 2);
        assert_eq!(stats.bad_lines, 0);
        assert_eq!(stats.skipped_lines, 1, "user 消息跳过");
        let first = &events[0];
        assert_eq!(first.session_id, "gemini-sess-1");
        assert_eq!(first.provider, "@gemini/google");
        assert_eq!(first.model, "gemini-3-flash-preview");
        // total=1085 是 inclusive total（含 cached）且 cached>0 → 扣掉 overlap：800+tool5=805。
        assert_eq!(first.usage.uncached_in, 805);
        assert_eq!(first.usage.output, 80, "output 50 + thoughts 30");
        assert_eq!(first.usage.cache_read, 200);
        let second = &events[1];
        // total=260 == input+output+cached（exclusive）→ input 不扣 cached。
        assert_eq!(second.usage.uncached_in, 200);
        assert_eq!(second.usage.output, 10);
        assert_eq!(second.usage.cache_read, 50);
    }

    #[test]
    fn gemini_json_document_handles_single_record_stats_and_fallback_mtime() {
        let single = r#"{"type":"gemini","model":"gemini-3-flash-preview","tokens":{"input":10,"output":2}}"#;
        let (events, stats) = parse_gemini_document(single, "stem", 1_767_312_000_000);
        assert_eq!(events.len(), 1);
        assert_eq!(stats.bad_lines, 0);
        assert_eq!(events[0].ts_ms, 1_767_312_000_000);
        assert_eq!(events[0].session_id, "stem");
        assert_eq!(events[0].usage.uncached_in, 10);

        let stats_doc = r#"{"sessionId":"s-stats","timestamp":"2026-12-13T12:00:00Z","stats":{"models":{"gemini-3-flash-preview":{"tokens":{"input":1000,"output":20,"cached":200,"tool":5,"thoughts":3}},"gemini-2.5-pro":{"tokens":{"input":50,"output":5}}}}}"#;
        let (events, stats) = parse_gemini_document(stats_doc, "stem", 0);
        assert_eq!(events.len(), 2);
        assert_eq!(stats.bad_lines, 0);
        let flash = events
            .iter()
            .find(|event| event.model == "gemini-3-flash-preview")
            .unwrap();
        // stats 走 subtract_cached_overlap：1000-200+tool5=805。
        assert_eq!(flash.usage.uncached_in, 805);
        assert_eq!(flash.usage.cache_read, 200);
        assert_eq!(flash.usage.output, 23);
        assert_eq!(flash.session_id, "s-stats");
        assert_eq!(
            flash.ts_ms,
            parse_iso8601_ms("2026-12-13T12:00:00Z").unwrap()
        );
    }

    #[test]
    fn gemini_reports_bad_lines_and_skips_missing_or_zero_tokens() {
        let mut parser = GeminiParser::new("fallback");
        parser.feed_line("{not json");
        parser.feed_line(
            r#"{"type":"gemini","model":"gemini-3-flash-preview","tokens":{"input":1,"output":1}}"#,
        );
        parser.feed_line(
            r#"{"type":"gemini","timestamp":"2026-12-13T12:00:00Z","model":"gemini-3-flash-preview","tokens":{"input":0,"output":0}}"#,
        );
        parser.feed_line(
            r#"{"type":"gemini","timestamp":"2026-12-13T12:00:00Z","model":"gemini-3-flash-preview"}"#,
        );
        parser.feed_line(r#"{"type":"user","timestamp":"2026-12-13T12:00:00Z","content":"hi"}"#);
        let (events, stats) = parser.into_parts();
        assert!(events.is_empty(), "缺时间 / 全 0 / 缺 tokens 都不产事件");
        assert_eq!(stats.bad_lines, 2, "坏 JSON + 缺时间");
        assert_eq!(stats.skipped_lines, 3);
        // 没有任何 model 记录（当前 model 为空）→ 不编造 unknown，跳过。
        let mut no_model = GeminiParser::new("fresh");
        no_model.feed_line(
            r#"{"type":"gemini","timestamp":"2026-12-13T12:00:00Z","tokens":{"input":1,"output":1}}"#,
        );
        let (events, stats) = no_model.into_parts();
        assert!(events.is_empty(), "缺 model 不产事件");
        assert_eq!(stats.skipped_lines, 1);
    }

    #[test]
    fn copilot_parses_receipts_dedupes_across_copies_and_normalizes_model() {
        let mut parser = CopilotParser::new("fallback-session");
        feed_all(&mut parser, COPILOT_JSONL, |parser, line| {
            parser.feed_line(line)
        });
        let (events, stats) = parser.into_parts();
        assert_eq!(events.len(), 2, "第二条同 accounting 的收据是复制件");
        assert_eq!(stats.bad_lines, 0);
        assert_eq!(stats.events, 2);
        assert!(
            stats.skipped_lines >= 3,
            "session.start + 复制件 + shutdown"
        );
        let first = &events[0];
        assert_eq!(first.session_id, "copilot-sess-1");
        assert_eq!(first.provider, "@copilot/github");
        assert_eq!(first.model, "claude-sonnet-4-5", "去掉 -1m 后缀");
        assert_eq!(
            first.ts_ms,
            parse_iso8601_ms("2026-12-13T14:00:10.000Z").unwrap()
        );
        assert_eq!(first.usage.uncached_in, 650, "1000-300-50");
        assert_eq!(first.usage.output, 200);
        assert_eq!(first.usage.cache_read, 300);
        assert_eq!(first.usage.cache_write, 50);
        let second = &events[1];
        assert_eq!(second.session_id, "fallback-session");
        assert_eq!(second.model, "gpt-5.2");
        assert_eq!(second.usage.output, 12);
        assert_eq!(second.usage.uncached_in, 0);
    }

    #[test]
    fn copilot_skips_bad_lines_missing_timestamp_and_zero_usage() {
        let mut parser = CopilotParser::new("fallback");
        parser.feed_line("{bad");
        parser.feed_line(
            r#"{"type":"session.usage_record","id":"a","data":{"usage":{"model":"gpt-5.2","outputTokens":5}}}"#,
        );
        parser.feed_line(
            r#"{"type":"session.usage_record","timestamp":"2026-12-13T14:00:00Z","data":{"usage":{"model":"gpt-5.2","outputTokens":0}}}"#,
        );
        parser.feed_line(
            r#"{"type":"session.usage_record","timestamp":"2026-12-13T14:00:00Z","data":{"usage":{"inputTokens":5,"outputTokens":1}}}"#,
        );
        parser.feed_line(
            r#"{"type":"session.usage_checkpoint","timestamp":"2026-12-13T14:00:00Z","data":{"modelMetrics":{}}}"#,
        );
        let (events, stats) = parser.into_parts();
        assert!(events.is_empty());
        assert_eq!(stats.bad_lines, 2, "坏 JSON + 缺时间");
        assert_eq!(stats.skipped_lines, 3, "全 0 + 缺 model + checkpoint");
    }

    #[test]
    fn openclaw_uses_model_change_and_dedupes_repeated_ids() {
        let mut parser = OpenClawParser::new("abc");
        feed_all(&mut parser, OPENCLAW_JSONL, |parser, line| {
            parser.feed_line(line)
        });
        let (events, stats) = parser.into_parts();
        assert_eq!(events.len(), 2);
        assert_eq!(stats.bad_lines, 0);
        assert_eq!(stats.events, 2);
        assert!(
            stats.skipped_lines >= 3,
            "model_change + 重复 id + user 消息"
        );
        let first = &events[0];
        assert_eq!(first.session_id, "abc");
        assert_eq!(first.provider, "@openclaw/openai-codex");
        assert_eq!(first.model, "gpt-5.2");
        assert_eq!(first.ts_ms, 1_769_753_935_279);
        assert_eq!(first.usage.uncached_in, 1660);
        assert_eq!(first.usage.output, 55);
        assert_eq!(first.usage.cache_read, 108_928);
        assert_eq!(first.usage.cache_write, 20);
        let second = &events[1];
        assert_eq!(second.provider, "@openclaw/deepseek");
        assert_eq!(second.model, "deepseek-v4-flash");
        assert_eq!(
            second.ts_ms,
            parse_iso8601_ms("2026-01-30T12:00:00.000Z").unwrap()
        );
        assert_eq!(second.usage.uncached_in, 100);
        assert_eq!(second.usage.cache_read, 10);
    }

    #[test]
    fn openclaw_skips_bad_lines_and_missing_usage() {
        let mut parser = OpenClawParser::new("s");
        parser.feed_line("{bad");
        parser.feed_line(
            r#"{"type":"message","message":{"role":"assistant","usage":{"input":5,"output":1}}}"#,
        );
        parser.feed_line(
            r#"{"type":"message","id":"z","message":{"role":"assistant","usage":{"input":0,"output":0},"timestamp":1769753935279}}"#,
        );
        parser.feed_line(
            r#"{"type":"message","id":"y","message":{"role":"user","usage":{"input":5,"output":1},"timestamp":1769753935279}}"#,
        );
        parser.feed_line(
            r#"{"type":"custom","customType":"model-snapshot","data":{"modelId":"gpt-5.2","provider":"openai"}}"#,
        );
        let (events, stats) = parser.into_parts();
        assert!(events.is_empty());
        assert_eq!(stats.bad_lines, 2, "坏 JSON + 缺时间");
        assert_eq!(stats.skipped_lines, 3, "全 0 + user + model-snapshot");
    }
}
