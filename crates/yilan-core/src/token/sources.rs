//! 非 DSH 来源的纯解析器（IO 在 `yilan-token`，编排在 `yilan-desktop`）。
//!
//! 各家格式只实现**最小可验证子集**（字段与假设见 `docs/m13-sources/contract.md`）：
//! - Claude Code：`~/.claude/projects/<encoded>/*.jsonl`，`type=="assistant"` 的
//!   `message.usage`；同一 `message.id` 重复行取累计用量最大的一次（流式分块写入）。
//! - Codex：`~/.codex/sessions/**.jsonl`，`event_msg/token_count` 的累计
//!   `total_token_usage` 与上一条做差；`cached_input_tokens` 是 input 的子集。
//! - OpenCode：`storage/message/<session>/<message>.json`，`role=="assistant"` 的
//!   `tokens{input,output,reasoning,cache{read,write}}`。
//!
//! 坏行只计数不中断；不认识的合法行计入 `skipped_lines`；不产生假 0 事件。

use std::collections::HashMap;

use serde_json::Value;

use crate::token::model::{TokenEvent, TokenUsage, FALLBACK_MODEL, UNKNOWN_PROVIDER};
use crate::token::source::TokenSource;

/// 解析统计（与 `yilan-token::FileScan` 的计数口径对齐）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SourceParseStats {
    pub lines: u64,
    pub events: u64,
    pub bad_lines: u64,
    pub skipped_lines: u64,
}

pub(crate) fn parse_json(line: &str) -> Result<Value, ()> {
    serde_json::from_str::<Value>(line).map_err(|_| ())
}

pub(crate) fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn u64_field(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_f64().filter(|v| *v >= 0.0).map(|v| v as u64))
            .unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

pub(crate) fn i64_number(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|v| v.round() as i64)),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// 公历日期 → 1970-01-01 起的天数（Howard Hinnant 算法）。
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn digits(bytes: &[u8], start: usize, len: usize) -> Option<i64> {
    let slice = bytes.get(start..start + len)?;
    if !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(slice).ok()?.parse().ok()
}

/// ISO-8601 → epoch ms（UTC）。接受 `Z` / `±HH:MM` / 无时区（按 UTC），
/// 小数秒最多 9 位（截断到毫秒）；不合法返回 `None`。
pub fn parse_iso8601_ms(text: &str) -> Option<i64> {
    let s = text.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    if bytes[4] != b'-' || bytes[7] != b'-' || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    if bytes[10] != b'T' && bytes[10] != b't' && bytes[10] != b' ' {
        return None;
    }
    let year = digits(bytes, 0, 4)?;
    let month = digits(bytes, 5, 2)?;
    let day = digits(bytes, 8, 2)?;
    let hour = digits(bytes, 11, 2)?;
    let minute = digits(bytes, 14, 2)?;
    let second = digits(bytes, 17, 2)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut index = 19usize;
    let mut millis = 0i64;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        let fraction = &s[start..index];
        if fraction.is_empty() || fraction.len() > 9 {
            return None;
        }
        let mut padded: String = fraction.chars().take(3).collect();
        while padded.len() < 3 {
            padded.push('0');
        }
        millis = padded.parse().ok()?;
    }
    let offset_seconds = match bytes.get(index) {
        None => 0i64,
        Some(b'Z') | Some(b'z') if index + 1 == bytes.len() => 0,
        Some(sign @ (b'+' | b'-')) => {
            if bytes.len() != index + 6 || bytes[index + 3] != b':' {
                return None;
            }
            let hours = digits(bytes, index + 1, 2)?;
            let minutes = digits(bytes, index + 4, 2)?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            let total = hours * 3600 + minutes * 60;
            if *sign == b'+' {
                total
            } else {
                -total
            }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_seconds;
    Some(seconds * 1000 + millis)
}

// ---------------------------------------------------------------------------
// Claude Code
// ---------------------------------------------------------------------------

/// `~/.claude/projects/<encoded-cwd>/<session>.jsonl` 的流式解析器（状态：去重与会话归属）。
#[derive(Debug)]
pub struct ClaudeCodeParser {
    fallback_session_id: String,
    cwd: Option<String>,
    events: Vec<TokenEvent>,
    /// dedupe key → events 下标；重复出现时保留累计用量更大的一条。
    by_key: HashMap<String, usize>,
    stats: SourceParseStats,
}

impl ClaudeCodeParser {
    pub fn new(fallback_session_id: &str) -> Self {
        Self {
            fallback_session_id: fallback_session_id.to_string(),
            cwd: None,
            events: Vec::new(),
            by_key: HashMap::new(),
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
        if let Some(cwd) = str_field(&value, "cwd") {
            self.cwd = Some(cwd.to_string());
        }
        if value.get("type").and_then(Value::as_str) != Some("assistant") {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(message) = value.get("message") else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        let model = str_field(message, "model").unwrap_or("");
        // Claude Code 的本地命令 / 合成消息带 `<synthetic>` 模型，不是真实模型用量。
        if model.is_empty() || model == "<synthetic>" {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(usage_value) = message.get("usage") else {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        };
        let usage = TokenUsage {
            uncached_in: u64_field(usage_value, "input_tokens"),
            output: u64_field(usage_value, "output_tokens"),
            cache_read: u64_field(usage_value, "cache_read_input_tokens"),
            cache_write: u64_field(usage_value, "cache_creation_input_tokens"),
        };
        if usage.total() == 0 {
            self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            return;
        }
        let Some(ts_ms) = value
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_iso8601_ms)
        else {
            self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
            return;
        };
        let session_id = str_field(&value, "sessionId")
            .map(str::to_string)
            .unwrap_or_else(|| self.fallback_session_id.clone());
        let cwd = self.cwd.clone().unwrap_or_default();
        let provider = TokenSource::ClaudeCode.tagged_provider("anthropic");
        // 同一 message.id 可能因流式输出写多行（用量递增）：取用量最大的一条。
        let key = str_field(message, "id")
            .map(str::to_string)
            .or_else(|| str_field(&value, "requestId").map(str::to_string));
        if let Some(key) = key {
            if let Some(&index) = self.by_key.get(&key) {
                let existing = &mut self.events[index];
                if usage.total() > existing.usage.total() {
                    existing.usage = usage;
                    existing.ts_ms = ts_ms;
                    existing.model = model.to_string();
                }
                self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                return;
            }
            let index = self.events.len();
            self.by_key.insert(key, index);
        }
        self.events.push(TokenEvent {
            session_id,
            cwd,
            provider,
            model: model.to_string(),
            ts_ms,
            usage,
        });
    }

    pub fn into_parts(mut self) -> (Vec<TokenEvent>, SourceParseStats) {
        if let Some(cwd) = self.cwd.as_deref() {
            for event in &mut self.events {
                if event.cwd.is_empty() {
                    event.cwd = cwd.to_string();
                }
            }
        }
        self.stats.events = self.events.len() as u64;
        (self.events, self.stats)
    }
}

// ---------------------------------------------------------------------------
// Codex
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CodexTotals {
    input: u64,
    cached: u64,
    output: u64,
}

/// `~/.codex/sessions/**/*.jsonl` 的解析器：累计用量做差，重复的 token_count 不重复计。
#[derive(Debug)]
pub struct CodexParser {
    fallback_session_id: String,
    session_id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    provider_name: Option<String>,
    previous: Option<CodexTotals>,
    events: Vec<TokenEvent>,
    stats: SourceParseStats,
}

impl CodexParser {
    pub fn new(fallback_session_id: &str) -> Self {
        Self {
            fallback_session_id: fallback_session_id.to_string(),
            session_id: None,
            cwd: None,
            model: None,
            provider_name: None,
            previous: None,
            events: Vec::new(),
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
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = value.get("payload").unwrap_or(&Value::Null);
        match kind {
            "session_meta" => {
                if let Some(id) = str_field(payload, "id") {
                    self.session_id = Some(id.to_string());
                }
                if let Some(cwd) = str_field(payload, "cwd") {
                    self.cwd = Some(cwd.to_string());
                }
                if let Some(provider) = str_field(payload, "model_provider") {
                    self.provider_name = Some(provider.to_string());
                }
                self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            }
            "turn_context" => {
                if let Some(cwd) = str_field(payload, "cwd") {
                    self.cwd = Some(cwd.to_string());
                }
                if let Some(model) = str_field(payload, "model") {
                    self.model = Some(model.to_string());
                }
                self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            }
            "event_msg" => {
                if payload.get("type").and_then(Value::as_str) != Some("token_count") {
                    self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                    return;
                }
                let Some(info) = payload.get("info") else {
                    self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                    return;
                };
                if !info.is_object() {
                    // info 为 null：无用量信息（例如本地命令后的空计数）。
                    self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                    return;
                }
                let totals_value = info
                    .get("total_token_usage")
                    .filter(|value| value.is_object())
                    .unwrap_or(info);
                let current = CodexTotals {
                    input: u64_field(totals_value, "input_tokens"),
                    cached: u64_field(totals_value, "cached_input_tokens"),
                    output: u64_field(totals_value, "output_tokens"),
                };
                if current.input == 0 && current.cached == 0 && current.output == 0 {
                    self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                    return;
                }
                let delta = match self.previous {
                    Some(previous)
                        if current.input >= previous.input
                            && current.cached >= previous.cached
                            && current.output >= previous.output =>
                    {
                        CodexTotals {
                            input: current.input - previous.input,
                            cached: current.cached - previous.cached,
                            output: current.output - previous.output,
                        }
                    }
                    // 首次出现或累计值回退（新会话 / 计数重置）：以当前值为新基线。
                    _ => current,
                };
                self.previous = Some(current);
                if delta.input == 0 && delta.cached == 0 && delta.output == 0 {
                    self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                    return;
                }
                let Some(ts_ms) = value
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .and_then(parse_iso8601_ms)
                else {
                    self.stats.bad_lines = self.stats.bad_lines.saturating_add(1);
                    return;
                };
                let usage = TokenUsage {
                    uncached_in: delta.input.saturating_sub(delta.cached),
                    output: delta.output,
                    cache_read: delta.cached,
                    cache_write: 0,
                };
                if usage.total() == 0 {
                    self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
                    return;
                }
                let provider_name = self.provider_name.as_deref().unwrap_or("openai");
                self.events.push(TokenEvent {
                    session_id: self
                        .session_id
                        .clone()
                        .unwrap_or_else(|| self.fallback_session_id.clone()),
                    cwd: self.cwd.clone().unwrap_or_default(),
                    provider: TokenSource::Codex.tagged_provider(provider_name),
                    model: self
                        .model
                        .clone()
                        .unwrap_or_else(|| FALLBACK_MODEL.to_string()),
                    ts_ms,
                    usage,
                });
            }
            _ => {
                self.stats.skipped_lines = self.stats.skipped_lines.saturating_add(1);
            }
        }
    }

    pub fn into_parts(mut self) -> (Vec<TokenEvent>, SourceParseStats) {
        if let Some(cwd) = self.cwd.as_deref() {
            for event in &mut self.events {
                if event.cwd.is_empty() {
                    event.cwd = cwd.to_string();
                }
            }
        }
        self.stats.events = self.events.len() as u64;
        (self.events, self.stats)
    }
}

// ---------------------------------------------------------------------------
// OpenCode
// ---------------------------------------------------------------------------

/// 解析一条 OpenCode 消息文档（`storage/message/<session>/<message>.json`）。
/// `cwd_hint` 来自同 session 的 session JSON（`directory` / `path.cwd`），可缺省。
pub fn parse_opencode_document(
    text: &str,
    fallback_session_id: &str,
    cwd_hint: Option<&str>,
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
    if value.get("role").and_then(Value::as_str) != Some("assistant") {
        stats.skipped_lines = 1;
        return (Vec::new(), stats);
    }
    let Some(tokens) = value.get("tokens") else {
        stats.skipped_lines = 1;
        return (Vec::new(), stats);
    };
    let cache = tokens.get("cache");
    let usage = TokenUsage {
        uncached_in: u64_field(tokens, "input"),
        output: u64_field(tokens, "output").saturating_add(u64_field(tokens, "reasoning")),
        cache_read: cache.map(|c| u64_field(c, "read")).unwrap_or(0),
        cache_write: cache.map(|c| u64_field(c, "write")).unwrap_or(0),
    };
    if usage.total() == 0 {
        stats.skipped_lines = 1;
        return (Vec::new(), stats);
    }
    let timestamp = value.get("time").and_then(|time| {
        time.get("completed")
            .and_then(i64_number)
            .or_else(|| time.get("created").and_then(i64_number))
    });
    let Some(ts_ms) = timestamp else {
        stats.bad_lines = 1;
        return (Vec::new(), stats);
    };
    let model = str_field(&value, "modelID")
        .or_else(|| value.get("model").and_then(|model| str_field(model, "id")))
        .unwrap_or(FALLBACK_MODEL);
    let provider = value
        .get("providerID")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
        .unwrap_or(UNKNOWN_PROVIDER);
    let session_id = str_field(&value, "sessionID")
        .map(str::to_string)
        .unwrap_or_else(|| fallback_session_id.to_string());
    let cwd = value
        .get("path")
        .and_then(|path| str_field(path, "cwd").or_else(|| str_field(path, "root")))
        .or(cwd_hint)
        .unwrap_or("")
        .to_string();
    stats.events = 1;
    let event = TokenEvent {
        session_id,
        cwd,
        provider: TokenSource::OpenCode.tagged_provider(provider),
        model: model.to_string(),
        ts_ms,
        usage,
    };
    (vec![event], stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE_LINE: &str = r#"{"parentUuid":null,"isSidechain":false,"cwd":"/Users/demo/look","sessionId":"cc-sess-1","type":"assistant","message":{"id":"msg_1","role":"assistant","model":"claude-sonnet-4-5","usage":{"input_tokens":10,"cache_creation_input_tokens":5,"cache_read_input_tokens":100,"output_tokens":20}},"requestId":"req_1","uuid":"u1","timestamp":"2026-12-13T12:08:58.123Z"}"#;

    #[test]
    fn iso8601_accepts_z_offset_fraction_and_rejects_garbage() {
        let utc = parse_iso8601_ms("2026-12-13T12:08:58.123Z").unwrap();
        assert_eq!(utc, 1_797_163_738_123);
        let offset = parse_iso8601_ms("2026-12-13T20:08:58.123+08:00").unwrap();
        assert_eq!(offset, utc);
        let no_zone = parse_iso8601_ms("2026-12-13T12:08:58").unwrap();
        assert_eq!(no_zone, 1_797_163_738_000);
        assert_eq!(
            parse_iso8601_ms("2026-12-13T12:08:58.1Z"),
            Some(1_797_163_738_100)
        );
        assert_eq!(parse_iso8601_ms("not-a-date"), None);
        assert_eq!(parse_iso8601_ms("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_iso8601_ms("2026-12-13T12:08:58+8"), None);
        assert_eq!(parse_iso8601_ms("2026-12-13"), None);
    }

    #[test]
    fn claude_parses_usage_and_maps_provider_tag() {
        let mut parser = ClaudeCodeParser::new("fallback");
        parser.feed_line(CLAUDE_LINE);
        let (events, stats) = parser.into_parts();
        assert_eq!(stats.bad_lines, 0);
        assert_eq!(stats.events, 1);
        let event = &events[0];
        assert_eq!(event.session_id, "cc-sess-1");
        assert_eq!(event.cwd, "/Users/demo/look");
        assert_eq!(event.model, "claude-sonnet-4-5");
        assert_eq!(event.ts_ms, 1_797_163_738_123);
        assert_eq!(event.provider, "@claude-code/anthropic");
        assert_eq!(event.usage.uncached_in, 10);
        assert_eq!(event.usage.output, 20);
        assert_eq!(event.usage.cache_read, 100);
        assert_eq!(event.usage.cache_write, 5);
    }

    #[test]
    fn claude_dedupes_streamed_message_and_keeps_largest_usage() {
        let first = CLAUDE_LINE.to_string();
        let larger = CLAUDE_LINE.replace(r#""output_tokens":20"#, r#""output_tokens":35"#);
        let smaller = CLAUDE_LINE.replace(r#""output_tokens":20"#, r#""output_tokens":9"#);
        let mut parser = ClaudeCodeParser::new("fallback");
        parser.feed_line(&first);
        parser.feed_line(&smaller);
        parser.feed_line(&larger);
        let (events, stats) = parser.into_parts();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].usage.output, 35);
        assert_eq!(stats.skipped_lines, 2);
        assert_eq!(stats.events, 1);
    }

    #[test]
    fn claude_skips_bad_synthetic_and_missing_usage_lines() {
        let mut parser = ClaudeCodeParser::new("fallback");
        parser.feed_line(r#"{"type":"assistant", broken"#);
        parser.feed_line(r#"{"type":"user","message":{"role":"user","content":"hi"}}"#);
        parser.feed_line(r#"{"type":"assistant","message":{"id":"m2","model":"<synthetic>","usage":{"input_tokens":9,"output_tokens":1}},"timestamp":"2026-12-13T12:08:58Z"}"#);
        parser.feed_line(r#"{"type":"assistant","message":{"id":"m3","model":"claude-sonnet-4-5"},"timestamp":"2026-12-13T12:08:58Z"}"#);
        parser.feed_line(r#"{"type":"assistant","message":{"id":"m4","model":"claude-sonnet-4-5","usage":{"input_tokens":0,"output_tokens":0}},"timestamp":"2026-12-13T12:08:58Z"}"#);
        parser.feed_line(r#"{"type":"assistant","message":{"id":"m5","model":"claude-sonnet-4-5","usage":{"input_tokens":3,"output_tokens":1}},"timestamp":"yesterday"}"#);
        let (events, stats) = parser.into_parts();
        assert!(events.is_empty());
        assert_eq!(stats.bad_lines, 2, "坏 JSON 与坏时间各 1");
        assert_eq!(stats.skipped_lines, 4);
    }

    #[test]
    fn claude_missing_fields_fall_back_without_fabricating() {
        // 缺 sessionId / cwd / usage 里部分字段：能算的照算，缺 cwd 就留空。
        let line = r#"{"type":"assistant","message":{"id":"m9","model":"claude-opus-4-1","usage":{"output_tokens":7}},"timestamp":"2026-12-13T12:08:58Z"}"#;
        let mut parser = ClaudeCodeParser::new("file-stem");
        parser.feed_line(line);
        let (events, _) = parser.into_parts();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].session_id, "file-stem");
        assert_eq!(events[0].cwd, "");
        assert_eq!(events[0].usage.output, 7);
        assert_eq!(events[0].usage.uncached_in, 0);
    }

    const CODEX_META: &str = r#"{"timestamp":"2026-12-13T10:00:00.000Z","type":"session_meta","payload":{"id":"codex-sess-1","cwd":"/Users/demo/api","model_provider":"openai"}}"#;
    const CODEX_TURN: &str = r#"{"timestamp":"2026-12-13T10:00:01.000Z","type":"turn_context","payload":{"cwd":"/Users/demo/api","model":"gpt-5-codex"}}"#;

    fn codex_count(ts: &str, input: u64, cached: u64, output: u64) -> String {
        format!(
            r#"{{"timestamp":"{ts}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output},"reasoning_output_tokens":0,"total_tokens":{total}}}}}}}}}"#,
            total = input + output
        )
    }

    #[test]
    fn codex_uses_cumulative_delta_and_subtracts_cached_from_input() {
        let mut parser = CodexParser::new("fallback");
        let (events, stats) = {
            parser.feed_line(CODEX_META);
            parser.feed_line(CODEX_TURN);
            parser.feed_line(&codex_count("2026-12-13T10:00:02.000Z", 100, 40, 10));
            parser.feed_line(&codex_count("2026-12-13T10:00:03.000Z", 100, 40, 10));
            parser.feed_line(&codex_count("2026-12-13T10:00:04.000Z", 160, 100, 30));
            parser.into_parts()
        };
        assert_eq!(events.len(), 2, "重复的累计行不产生第二个事件");
        assert_eq!(stats.events, 2);
        let first = &events[0];
        assert_eq!(first.session_id, "codex-sess-1");
        assert_eq!(first.cwd, "/Users/demo/api");
        assert_eq!(first.model, "gpt-5-codex");
        assert_eq!(first.provider, "@codex/openai");
        assert_eq!(first.usage.uncached_in, 60);
        assert_eq!(first.usage.cache_read, 40);
        assert_eq!(first.usage.output, 10);
        let second = &events[1];
        assert_eq!(second.usage.uncached_in, 0, "60 输入增量 30 全在缓存里");
        assert_eq!(second.usage.cache_read, 60);
        assert_eq!(second.usage.output, 20);
        assert_eq!(second.ts_ms, 1_797_156_004_000);
    }

    #[test]
    fn codex_counter_reset_rebuilds_baseline_and_null_info_is_skipped() {
        let mut parser = CodexParser::new("fallback");
        parser.feed_line(CODEX_META);
        parser.feed_line(CODEX_TURN);
        parser.feed_line(&codex_count("2026-12-13T10:00:02.000Z", 500, 100, 50));
        parser.feed_line(r#"{"timestamp":"2026-12-13T10:00:03.000Z","type":"event_msg","payload":{"type":"token_count","info":null}}"#);
        // 累计值回退 = 新基线，应从当前值重新计，而不是 saturating 成 0。
        parser.feed_line(&codex_count("2026-12-13T10:00:04.000Z", 30, 10, 5));
        parser.feed_line(r#"{"type":"event_msg", not json"#);
        let (events, stats) = parser.into_parts();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].usage.uncached_in, 20);
        assert_eq!(events[1].usage.cache_read, 10);
        assert_eq!(events[1].usage.output, 5);
        assert_eq!(stats.bad_lines, 1);
        assert!(stats.skipped_lines >= 3);
    }

    #[test]
    fn codex_without_turn_context_uses_fallback_model_and_no_cwd() {
        let mut parser = CodexParser::new("rollout-file");
        parser.feed_line(&codex_count("2026-12-13T10:00:02.000Z", 12, 2, 3));
        let (events, _) = parser.into_parts();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].session_id, "rollout-file");
        assert_eq!(events[0].cwd, "");
        assert_eq!(events[0].model, FALLBACK_MODEL);
    }

    #[test]
    fn opencode_parses_assistant_message_with_cache_and_hint_cwd() {
        let doc = r#"{"id":"msg_1","sessionID":"ses_1","role":"assistant","providerID":"anthropic","modelID":"claude-sonnet-4-5","time":{"created":1797163738000,"completed":1797163739000},"tokens":{"input":50,"output":20,"reasoning":5,"cache":{"read":300,"write":10}}}"#;
        let (events, stats) = parse_opencode_document(doc, "dir-session", Some("/Users/demo/ui"));
        assert_eq!(stats.events, 1);
        assert_eq!(stats.bad_lines, 0);
        let event = &events[0];
        assert_eq!(event.session_id, "ses_1");
        assert_eq!(event.cwd, "/Users/demo/ui");
        assert_eq!(event.provider, "@opencode/anthropic");
        assert_eq!(event.model, "claude-sonnet-4-5");
        assert_eq!(event.ts_ms, 1_797_163_739_000);
        assert_eq!(event.usage.uncached_in, 50);
        assert_eq!(event.usage.output, 25);
        assert_eq!(event.usage.cache_read, 300);
        assert_eq!(event.usage.cache_write, 10);
    }

    #[test]
    fn opencode_rejects_user_or_broken_and_uses_created_time() {
        let user = r#"{"role":"user","time":{"created":1}}"#;
        let (events, stats) = parse_opencode_document(user, "s", None);
        assert!(events.is_empty());
        assert_eq!(stats.skipped_lines, 1);
        let (events, stats) = parse_opencode_document("{oops", "s", None);
        assert!(events.is_empty());
        assert_eq!(stats.bad_lines, 1);
        let doc = r#"{"role":"assistant","modelID":"m","providerID":"p","time":{"created":1797163738000},"tokens":{"input":1,"output":2}}"#;
        let (events, _) = parse_opencode_document(doc, "dir-session", None);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].session_id, "dir-session");
        assert_eq!(events[0].ts_ms, 1_797_163_738_000);
    }

    #[test]
    fn opencode_missing_time_or_zero_tokens_is_not_an_event() {
        let no_time = r#"{"role":"assistant","modelID":"m","tokens":{"input":5,"output":1}}"#;
        let (events, stats) = parse_opencode_document(no_time, "s", None);
        assert!(events.is_empty());
        assert_eq!(stats.bad_lines, 1);
        let zero = r#"{"role":"assistant","modelID":"m","time":{"created":1},"tokens":{"input":0,"output":0,"cache":{"read":0,"write":0}}}"#;
        let (events, stats) = parse_opencode_document(zero, "s", None);
        assert!(events.is_empty());
        assert_eq!(stats.skipped_lines, 1);
    }
}
