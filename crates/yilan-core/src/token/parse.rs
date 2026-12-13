//! 会话事件流行解析：只认 `type=="session"` 与 `type=="assistant/message"`。
//!
//! 性能约定：先做廉价子串判断（memchr），再做「定点提取」usage / provider / model，
//! 避免对每行都跑完整 `serde_json`；定点提取失败时回落完整解析，保证正确性。

use memchr::memmem;
use serde::Deserialize;

use crate::token::model::{TokenUsage, FALLBACK_MODEL, UNKNOWN_PROVIDER};

/// 解析结果：会话头（带 cwd）或一条用量事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedLine {
    Session {
        id: Option<String>,
        cwd: Option<String>,
    },
    Usage {
        ts_ms: i64,
        provider: String,
        model: String,
        usage: TokenUsage,
    },
}

const SESSION_HEAD_BYTES: usize = 8192;
/// 事件类型总在行首：只在头部找类型标记，避免正文里出现同名子串时误判。
const HEAD_BYTES: usize = 128;
const TS_MIN: i64 = 1_500_000_000_000;
const TS_MAX: i64 = 2_100_000_000_000;

fn head_has(line: &[u8], needle: &[u8]) -> bool {
    let head = &line[..line.len().min(HEAD_BYTES)];
    memmem::find(head, needle).is_some()
}

fn skip_ws(line: &[u8], mut index: usize) -> usize {
    while let Some(byte) = line.get(index) {
        if !byte.is_ascii_whitespace() {
            break;
        }
        index += 1;
    }
    index
}

/// 取行首 `{"type":"..."` 里的类型值（允许空白），不做 JSON 解析。
pub fn type_at_head(line: &[u8]) -> Option<&'static str> {
    let mut index = skip_ws(line, 0);
    if line.get(index) != Some(&b'{') {
        return None;
    }
    index = skip_ws(line, index + 1);
    if !line.get(index..)?.starts_with(b"\"type\"") {
        return None;
    }
    index = skip_ws(line, index + 6);
    if line.get(index) != Some(&b':') {
        return None;
    }
    index = skip_ws(line, index + 1);
    if line.get(index) != Some(&b'"') {
        return None;
    }
    index += 1;
    let end = index + line.get(index..)?.iter().position(|byte| *byte == b'"')?;
    match line.get(index..end)? {
        b"session" => Some("session"),
        b"assistant/message" => Some("assistant/message"),
        _ => None,
    }
}

/// 廉价过滤：只有这两类事件值得进 JSON 解析。
#[inline]
pub fn interesting(line: &[u8]) -> bool {
    match type_at_head(line) {
        Some(_) => true,
        None => {
            line.len() <= SESSION_HEAD_BYTES && head_has(line, b"\"type\":\"assistant/message\"")
        }
    }
}

/// 解析一行（不含换行）。坏行 / 不关心的行返回 None。
pub fn parse_line(line: &str) -> Option<ParsedLine> {
    let bytes = line.as_bytes();
    match type_at_head(bytes) {
        Some("assistant/message") => {
            parse_assistant_fast(line).or_else(|| parse_assistant_full(line))
        }
        Some("session") => parse_session(line),
        Some(_) => None,
        None if head_has(bytes, b"\"type\":\"assistant/message\"") => parse_assistant_full(line),
        None => None,
    }
}

fn parse_session(line: &str) -> Option<ParsedLine> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    if value.get("type").and_then(|item| item.as_str()) != Some("session") {
        return None;
    }
    Some(ParsedLine::Session {
        id: value
            .get("id")
            .and_then(|item| item.as_str())
            .map(str::to_string),
        cwd: value
            .get("cwd")
            .and_then(|item| item.as_str())
            .map(str::to_string),
    })
}

fn parse_assistant_fast(line: &str) -> Option<ParsedLine> {
    let ts_ms = extract_i64(line, "\"time\":")?;
    if !(TS_MIN..TS_MAX).contains(&ts_ms) {
        return None;
    }
    let usage = extract_usage(line)?;
    let (provider, model) = extract_source(line);
    Some(ParsedLine::Usage {
        ts_ms,
        provider,
        model,
        usage,
    })
}

fn parse_assistant_full(line: &str) -> Option<ParsedLine> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    if value.get("type").and_then(|item| item.as_str()) != Some("assistant/message") {
        return None;
    }
    let ts_ms = value.get("time").and_then(|item| item.as_i64())?;
    let usage = value.get("data")?.get("usage")?;
    let usage = TokenUsage {
        uncached_in: usage
            .get("inputTokens")
            .and_then(|item| item.as_u64())
            .unwrap_or(0),
        output: usage
            .get("outputTokens")
            .and_then(|item| item.as_u64())
            .unwrap_or(0),
        cache_read: usage
            .get("cacheReadTokens")
            .and_then(|item| item.as_u64())
            .unwrap_or(0),
        cache_write: usage
            .get("cacheWriteTokens")
            .and_then(|item| item.as_u64())
            .unwrap_or(0),
    };
    let source = value
        .get("data")
        .and_then(|data| data.get("message"))
        .and_then(|message| message.get("source"));
    Some(ParsedLine::Usage {
        ts_ms,
        provider: source
            .and_then(|source| source.get("provider"))
            .and_then(|item| item.as_str())
            .unwrap_or(UNKNOWN_PROVIDER)
            .to_string(),
        model: source
            .and_then(|source| source.get("model"))
            .and_then(|item| item.as_str())
            .unwrap_or(FALLBACK_MODEL)
            .to_string(),
        usage,
    })
}

/// 取 `"usage":{...}` 对象（限长 + 括号配对，跳过字符串内部）。
pub fn extract_usage(line: &str) -> Option<TokenUsage> {
    let index = memmem::find(line.as_bytes(), b"\"usage\":")?;
    let after = line.get(index + 8..)?.trim_start();
    if !after.starts_with('{') {
        return None;
    }
    let end = object_end(after)?;
    let parsed: UsageJson = serde_json::from_str(&after[..end]).ok()?;
    Some(TokenUsage {
        uncached_in: parsed.input_tokens,
        output: parsed.output_tokens,
        cache_read: parsed.cache_read_tokens,
        cache_write: parsed.cache_write_tokens,
    })
}

fn extract_i64(line: &str, key: &str) -> Option<i64> {
    let index = memmem::find(line.as_bytes(), key.as_bytes())? + key.len();
    let rest = line.get(index..)?.trim_start();
    let end = rest
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '-'))
        .unwrap_or(rest.len());
    rest.get(..end)?.parse().ok()
}

/// 从 `data.message.source` 对象取 provider / model。
///
/// 行里可能先出现 `"source":"delegation"` 这类字符串字段、或 source 内部还有
/// `replayState.response.model`，所以只认第一个「对象且含 provider 或 model」的 source。
fn extract_source(line: &str) -> (String, String) {
    let bytes = line.as_bytes();
    let needle = b"\"source\":";
    let mut search = 0usize;
    while let Some(found) = memmem::find(&bytes[search..], needle) {
        let start = search + found + needle.len();
        search = start;
        let Some(rest) = line.get(start..) else {
            break;
        };
        let rest = rest.trim_start();
        if !rest.starts_with('{') {
            continue;
        }
        let Some(end) = object_end(rest) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&rest[..end]) else {
            continue;
        };
        if value.get("provider").is_none() && value.get("model").is_none() {
            continue;
        }
        return (
            value
                .get("provider")
                .and_then(|item| item.as_str())
                .unwrap_or(UNKNOWN_PROVIDER)
                .to_string(),
            value
                .get("model")
                .and_then(|item| item.as_str())
                .unwrap_or(FALLBACK_MODEL)
                .to_string(),
        );
    }
    (UNKNOWN_PROVIDER.to_string(), FALLBACK_MODEL.to_string())
}

/// 从 `{` 起找到配对 `}` 的下一个字节位置，跳过字符串与转义。
fn object_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, byte) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageJson {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_tokens: u64,
    #[serde(default)]
    cache_write_tokens: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = r#"{"type":"session","version":4,"id":"sess-1","createdAt":1792159475947,"cwd":"/Users/bsfeng/Documents/skills","parentSession":null,"origin":"subagent"}"#;

    const MESSAGE: &str = r#"{"type":"assistant/message","seq":16,"time":1792159477767,"data":{"turn":1,"step":1,"message":{"role":"assistant","content":[{"type":"text","text":"你好"}],"source":{"provider":"deepseek-account","model":"deepseek-flash"}},"usage":{"inputTokens":189,"outputTokens":380,"cacheReadTokens":12160,"cacheWriteTokens":0,"totalTokens":12729}}}"#;

    #[test]
    fn parses_session_event_with_cwd_and_id() {
        assert_eq!(
            parse_line(SESSION),
            Some(ParsedLine::Session {
                id: Some("sess-1".to_string()),
                cwd: Some("/Users/bsfeng/Documents/skills".to_string()),
            })
        );
    }

    #[test]
    fn parses_assistant_usage_with_provider_and_model() {
        let parsed = parse_line(MESSAGE).expect("应解析出用量");
        match parsed {
            ParsedLine::Usage {
                ts_ms,
                provider,
                model,
                usage,
            } => {
                assert_eq!(ts_ms, 1_792_159_477_767);
                assert_eq!(provider, "deepseek-account");
                assert_eq!(model, "deepseek-flash");
                assert_eq!(
                    usage,
                    TokenUsage {
                        uncached_in: 189,
                        output: 380,
                        cache_read: 12160,
                        cache_write: 0,
                    }
                );
                assert_eq!(usage.total(), 12_729);
            }
            other => panic!("应为用量事件，实际 {other:?}"),
        }
    }

    #[test]
    fn missing_source_falls_back_to_unknown_and_dash() {
        let line = r#"{"type":"assistant/message","time":1792159477767,"data":{"message":{"role":"assistant"},"usage":{"inputTokens":10,"outputTokens":2,"cacheReadTokens":0,"cacheWriteTokens":0}}}"#;
        match parse_line(line) {
            Some(ParsedLine::Usage {
                provider, model, ..
            }) => {
                assert_eq!(provider, UNKNOWN_PROVIDER);
                assert_eq!(model, FALLBACK_MODEL);
            }
            other => panic!("应为用量事件，实际 {other:?}"),
        }
    }

    #[test]
    fn missing_usage_is_skipped() {
        let line = r#"{"type":"assistant/message","time":1792159477767,"data":{"message":{"role":"assistant","content":[]}}}"#;
        assert_eq!(parse_line(line), None);
    }

    #[test]
    fn malformed_and_unrelated_lines_are_skipped() {
        assert_eq!(parse_line("{not json"), None);
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line(r#"{"type":"user/message","time":1}"#), None);
        // 带 cwd 但不是 session 类型
        assert_eq!(parse_line(r#"{"type":"session/start","cwd":"/tmp"}"#), None);
    }

    #[test]
    fn cheap_filter_matches_only_two_event_kinds() {
        assert!(interesting(MESSAGE.as_bytes()));
        assert!(interesting(SESSION.as_bytes()));
        assert!(!interesting(
            br#"{"type":"tool/result","data":{"output":"assistant/message"}}"#
        ));
        assert!(!interesting(
            r#"{"type":"user/message","time":1}"#.as_bytes()
        ));
    }

    #[test]
    fn usage_lookup_ignores_escaped_usage_inside_content() {
        let line = r#"{"type":"assistant/message","time":1792159477767,"data":{"message":{"content":[{"type":"text","text":"{\"usage\":{\"inputTokens\":999}}"}],"source":{"provider":"p","model":"m"}},"usage":{"inputTokens":7,"outputTokens":3,"cacheReadTokens":0,"cacheWriteTokens":0}}}"#;
        match parse_line(line) {
            Some(ParsedLine::Usage { usage, .. }) => {
                assert_eq!(usage.uncached_in, 7);
                assert_eq!(usage.output, 3);
            }
            other => panic!("应取真实 usage，实际 {other:?}"),
        }
    }

    #[test]
    fn usage_extraction_survives_nested_braces_in_strings() {
        let line = r#"{"type":"assistant/message","time":1792159477767,"data":{"message":{"content":[{"type":"text","text":"a}b{c"}],"source":{"provider":"p","model":"m"}},"usage":{"inputTokens":1,"outputTokens":2,"cacheReadTokens":3,"cacheWriteTokens":4}}}"#;
        let usage = extract_usage(line).expect("应提取 usage");
        assert_eq!(usage.uncached_in, 1);
        assert_eq!(usage.output, 2);
        assert_eq!(usage.cache_read, 3);
        assert_eq!(usage.cache_write, 4);
    }

    #[test]
    fn source_extraction_ignores_replay_state_model() {
        let line = r#"{"type":"assistant/message","time":1792159477767,"data":{"message":{"source":{"kind":"model","provider":"deepseek-account","model":"deepseek-flash","replayState":{"response":{"model":"old-model"}}}},"usage":{"inputTokens":1,"outputTokens":1,"cacheReadTokens":1,"cacheWriteTokens":0}}}"#;
        match parse_line(line) {
            Some(ParsedLine::Usage {
                provider, model, ..
            }) => {
                assert_eq!(provider, "deepseek-account");
                assert_eq!(model, "deepseek-flash");
            }
            other => panic!("应为用量事件，实际 {other:?}"),
        }
    }

    #[test]
    fn source_extraction_skips_string_source_fields() {
        let line = r#"{"type":"assistant/message","time":1792159477767,"data":{"source":"delegation","message":{"source":{"provider":"p","model":"m"}},"usage":{"inputTokens":1,"outputTokens":2,"cacheReadTokens":3,"cacheWriteTokens":4}}}"#;
        match parse_line(line) {
            Some(ParsedLine::Usage {
                provider, model, ..
            }) => {
                assert_eq!(provider, "p");
                assert_eq!(model, "m");
            }
            other => panic!("应为用量事件，实际 {other:?}"),
        }
    }

    #[test]
    fn content_key_dedupes_identical_events_only() {
        use crate::token::model::{content_key, TokenEvent};
        let event = TokenEvent {
            session_id: "s1".to_string(),
            cwd: "/tmp".to_string(),
            provider: "p".to_string(),
            model: "m".to_string(),
            ts_ms: 100,
            usage: TokenUsage {
                uncached_in: 1,
                output: 2,
                cache_read: 3,
                cache_write: 0,
            },
        };
        let mut same = event.clone();
        same.cwd = "/other".to_string();
        assert_eq!(content_key(&event), content_key(&same));
        let mut different = event.clone();
        different.usage.output = 9;
        assert_ne!(content_key(&event), content_key(&different));
    }
}
