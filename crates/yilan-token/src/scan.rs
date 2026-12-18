//! 单文件扫描：zstd 多帧流式解码（ZSTD_decompressStream 自动续帧）+ 逐行解析。
//!
//! 逐行先用 `interesting` 廉价过滤，命中才进 JSON；坏行只计数不中断。

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use crate::discover::SessionFile;
use yilan_core::token::source::TokenSource;
use yilan_core::token::sources::SourceParseStats;
use yilan_core::token::{
    interesting, parse_gemini_document, parse_line, parse_opencode_document, ClaudeCodeParser,
    CodexParser, CopilotParser, GeminiParser, OpenClawParser, ParsedLine, TokenEvent,
};

/// 单文件扫描结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileScan {
    pub source: TokenSource,
    /// 会话 id = 目录名（`<sessionId>`），不从事件里取。
    pub session_id: String,
    /// 只从 `session` 事件取，不从目录名反解。
    pub cwd: Option<String>,
    pub events: Vec<TokenEvent>,
    /// 命中廉价过滤的行数（含坏行），用于自查。
    pub interesting_lines: u64,
    pub usage_lines: u64,
    pub bad_lines: u64,
}

#[derive(Debug)]
pub struct ScanError {
    pub path: PathBuf,
    pub message: String,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "扫描失败 {}：{}", self.path.display(), self.message)
    }
}

impl std::error::Error for ScanError {}

/// 扫描一个会话文件；`fallback_session_id` 取父目录名。
pub fn scan_file(path: &Path, fallback_session_id: &str) -> Result<FileScan, ScanError> {
    let file = File::open(path).map_err(|err| error(path, err))?;
    scan_reader(file, fallback_session_id).map_err(|err| error(path, err))
}

/// 从任意「zstd 多帧字节流」读，便于单测直接喂内存数据。
pub fn scan_reader<R: Read>(reader: R, fallback_session_id: &str) -> std::io::Result<FileScan> {
    let decoder = zstd::stream::read::Decoder::new(reader)?;
    let mut reader = BufReader::with_capacity(256 * 1024, decoder);
    let mut scan = FileScan {
        session_id: fallback_session_id.to_string(),
        source: TokenSource::Dsh,
        ..FileScan::default()
    };
    let mut cwd: Option<String> = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        while matches!(line.last(), Some(b'\n') | Some(b'\r')) {
            line.pop();
        }
        if line.is_empty() || !interesting(&line) {
            continue;
        }
        scan.interesting_lines = scan.interesting_lines.saturating_add(1);
        let text = match std::str::from_utf8(&line) {
            Ok(text) => text,
            Err(_) => {
                scan.bad_lines = scan.bad_lines.saturating_add(1);
                continue;
            }
        };
        match parse_line(text) {
            Some(ParsedLine::Session { id: _, cwd: found }) => {
                // 契约：session_id 取目录名（`<sessionId>` 目录），session 事件只用来取 cwd。
                if let Some(found) = found.filter(|value| !value.is_empty()) {
                    cwd = Some(found);
                }
            }
            Some(ParsedLine::Usage {
                ts_ms,
                provider,
                model,
                usage,
            }) => {
                scan.usage_lines = scan.usage_lines.saturating_add(1);
                scan.events.push(TokenEvent {
                    session_id: String::new(),
                    cwd: String::new(),
                    provider,
                    model,
                    ts_ms,
                    usage,
                });
            }
            None => {
                scan.bad_lines = scan.bad_lines.saturating_add(1);
            }
        }
    }

    if let Some(cwd) = cwd.as_deref() {
        for event in &mut scan.events {
            event.cwd = cwd.to_string();
        }
    }
    scan.cwd = cwd;
    let session_id = scan.session_id.clone();
    for event in &mut scan.events {
        event.session_id.clone_from(&session_id);
    }
    Ok(scan)
}

/// 按文件并行扫描一片：结果顺序不保证，调用方按需聚合。
pub fn scan_chunk(
    paths: &[PathBuf],
    threads: usize,
) -> Vec<(PathBuf, Result<FileScan, ScanError>)> {
    let threads = threads.max(1).min(paths.len().max(1));
    let mut results = Vec::with_capacity(paths.len());
    if paths.is_empty() {
        return results;
    }
    std::thread::scope(|scope| {
        let (sender, receiver) = std::sync::mpsc::channel();
        for worker in 0..threads {
            let sender = sender.clone();
            let slice = paths;
            scope.spawn(move || {
                for index in (worker..slice.len()).step_by(threads) {
                    let path = slice[index].clone();
                    let fallback = path
                        .parent()
                        .and_then(|dir| dir.file_name())
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let result = scan_file(&path, &fallback);
                    if sender.send((path, result)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(sender);
        results.extend(receiver);
    });
    results
}

enum PlainParser {
    Claude(ClaudeCodeParser),
    Codex(CodexParser),
    Gemini(GeminiParser),
    Copilot(CopilotParser),
    OpenClaw(OpenClawParser),
}

/// 按来源扫描一个文件：DSH 走 zstd 多帧；Claude / Codex / Copilot / OpenClaw 走 JSONL；
/// Gemini 走 JSONL 或整文件 JSON；OpenCode 整文件 JSON。
pub fn scan_source_file(file: &SessionFile) -> Result<FileScan, ScanError> {
    match file.source {
        TokenSource::Dsh => scan_file(&file.path, &file.session_id),
        TokenSource::ClaudeCode
        | TokenSource::Codex
        | TokenSource::Copilot
        | TokenSource::OpenClaw => scan_jsonl_plain(file),
        TokenSource::Gemini => match file.path.extension().and_then(|ext| ext.to_str()) {
            Some("jsonl") => scan_jsonl_plain(file),
            _ => scan_gemini_document_file(file),
        },
        TokenSource::OpenCode => scan_opencode_file(file),
    }
}

fn scan_jsonl_plain(file: &SessionFile) -> Result<FileScan, ScanError> {
    let handle = File::open(&file.path).map_err(|err| error(&file.path, err))?;
    let mut reader = BufReader::with_capacity(256 * 1024, handle);
    let mut parser = match file.source {
        TokenSource::ClaudeCode => PlainParser::Claude(ClaudeCodeParser::new(&file.session_id)),
        TokenSource::Codex => PlainParser::Codex(CodexParser::new(&file.session_id)),
        TokenSource::Gemini => PlainParser::Gemini(GeminiParser::new(&file.session_id)),
        TokenSource::Copilot => PlainParser::Copilot(CopilotParser::new(&file.session_id)),
        TokenSource::OpenClaw => PlainParser::OpenClaw(OpenClawParser::new(&file.session_id)),
        _ => unreachable!("scan_jsonl_plain 只处理 JSONL 来源"),
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader
            .read_until(b'\n', &mut line)
            .map_err(|err| error(&file.path, err))?;
        if read == 0 {
            break;
        }
        while matches!(line.last(), Some(b'\n') | Some(b'\r')) {
            line.pop();
        }
        if line.is_empty() {
            continue;
        }
        // 非 UTF-8 字节按替换字符处理，后续 JSON 解析失败计坏行，不中断。
        let text = String::from_utf8_lossy(&line);
        match &mut parser {
            PlainParser::Claude(parser) => parser.feed_line(&text),
            PlainParser::Codex(parser) => parser.feed_line(&text),
            PlainParser::Gemini(parser) => parser.feed_line(&text),
            PlainParser::Copilot(parser) => parser.feed_line(&text),
            PlainParser::OpenClaw(parser) => parser.feed_line(&text),
        }
    }
    let (events, stats) = match parser {
        PlainParser::Claude(parser) => parser.into_parts(),
        PlainParser::Codex(parser) => parser.into_parts(),
        PlainParser::Gemini(parser) => parser.into_parts(),
        PlainParser::Copilot(parser) => parser.into_parts(),
        PlainParser::OpenClaw(parser) => parser.into_parts(),
    };
    Ok(scan_from_parts(file, events, stats))
}

/// Gemini CLI 整文件 JSON（`messages[]` / 单记录 / `stats`）；mtime 作为缺时间 fallback。
fn scan_gemini_document_file(file: &SessionFile) -> Result<FileScan, ScanError> {
    let bytes = std::fs::read(&file.path).map_err(|err| error(&file.path, err))?;
    let text = String::from_utf8_lossy(&bytes);
    let (events, stats) = parse_gemini_document(&text, &file.session_id, file.mtime_ms);
    Ok(scan_from_parts(file, events, stats))
}

fn scan_opencode_file(file: &SessionFile) -> Result<FileScan, ScanError> {
    let bytes = std::fs::read(&file.path).map_err(|err| error(&file.path, err))?;
    let text = String::from_utf8_lossy(&bytes);
    let (events, stats) =
        parse_opencode_document(&text, &file.session_id, file.cwd_hint.as_deref());
    Ok(scan_from_parts(file, events, stats))
}

fn scan_from_parts(
    file: &SessionFile,
    events: Vec<TokenEvent>,
    stats: SourceParseStats,
) -> FileScan {
    let cwd = events
        .iter()
        .map(|event| event.cwd.as_str())
        .find(|cwd| !cwd.is_empty())
        .map(str::to_string);
    FileScan {
        source: file.source,
        session_id: file.session_id.clone(),
        cwd,
        events,
        interesting_lines: stats.lines,
        usage_lines: stats.events,
        bad_lines: stats.bad_lines,
    }
}

/// 按 SessionFile 并行扫描一片（多源）；结果顺序不保证，调用方按路径匹配。
pub fn scan_sources_chunk(
    files: &[SessionFile],
    threads: usize,
) -> Vec<(PathBuf, Result<FileScan, ScanError>)> {
    let threads = threads.max(1).min(files.len().max(1));
    let mut results = Vec::with_capacity(files.len());
    if files.is_empty() {
        return results;
    }
    std::thread::scope(|scope| {
        let (sender, receiver) = std::sync::mpsc::channel();
        for worker in 0..threads {
            let sender = sender.clone();
            scope.spawn(move || {
                for index in (worker..files.len()).step_by(threads) {
                    let file = &files[index];
                    let result = scan_source_file(file);
                    if sender.send((file.path.clone(), result)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(sender);
        results.extend(receiver);
    });
    results
}

fn error(path: &Path, err: impl std::fmt::Display) -> ScanError {
    ScanError {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const SESSION: &str = r#"{"type":"session","version":4,"id":"sess-real","cwd":"/Users/bsfeng/IdeaProjects/look","origin":"subagent"}"#;

    fn usage_line(ts: i64, input: u64, output: u64, cache_read: u64) -> String {
        format!(
            r#"{{"type":"assistant/message","seq":1,"time":{ts},"data":{{"message":{{"source":{{"provider":"deepseek-account","model":"deepseek-flash"}}}},"usage":{{"inputTokens":{input},"outputTokens":{output},"cacheReadTokens":{cache_read},"cacheWriteTokens":0}}}}}}"#
        )
    }

    fn zstd_frames(lines: &[String]) -> Vec<u8> {
        // 每个事件单独压一帧再拼接：模拟真实数据源的「多帧追加」。
        let mut out = Vec::new();
        for line in lines {
            let mut payload = line.clone();
            payload.push('\n');
            out.extend(zstd::encode_all(payload.as_bytes(), 3).unwrap());
        }
        out
    }

    #[test]
    fn multi_frame_stream_decodes_every_frame() {
        let bytes = zstd_frames(&[
            SESSION.to_string(),
            usage_line(1_792_159_477_767, 100, 20, 300),
            usage_line(1_792_159_478_000, 1, 2, 3),
        ]);
        let scan = scan_reader(bytes.as_slice(), "fallback-id").unwrap();
        assert_eq!(scan.session_id, "fallback-id", "会话 id 取目录名");
        assert_eq!(scan.cwd.as_deref(), Some("/Users/bsfeng/IdeaProjects/look"));
        assert_eq!(scan.events.len(), 2);
        assert_eq!(scan.usage_lines, 2);
        assert_eq!(scan.bad_lines, 0);
        assert_eq!(scan.events[0].usage.cache_read, 300);
        assert_eq!(scan.events[0].cwd, "/Users/bsfeng/IdeaProjects/look");
        assert_eq!(scan.events[1].session_id, "fallback-id");
    }

    #[test]
    fn missing_session_event_falls_back_to_directory_id_and_empty_cwd() {
        let bytes = zstd_frames(&[usage_line(1_792_159_477_767, 1, 1, 1)]);
        let scan = scan_reader(bytes.as_slice(), "dir-id").unwrap();
        assert_eq!(scan.session_id, "dir-id");
        assert_eq!(scan.cwd, None);
        assert_eq!(scan.events[0].cwd, "");
    }

    #[test]
    fn bad_json_lines_are_counted_but_do_not_stop_the_scan() {
        let bytes = zstd_frames(&[
            SESSION.to_string(),
            r#"{"type":"assistant/message", broken json"#.to_string(),
            usage_line(1_792_159_477_767, 5, 0, 0),
        ]);
        let scan = scan_reader(bytes.as_slice(), "id").unwrap();
        assert_eq!(scan.events.len(), 1);
        assert_eq!(scan.bad_lines, 1);
    }

    #[test]
    fn scan_chunk_scans_every_path_in_parallel() {
        let base = std::env::temp_dir().join(format!("yilan-token-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut paths = Vec::new();
        for index in 0..6 {
            let path = base.join(format!("session.v{index}.jsonl.zstd"));
            let bytes = zstd_frames(&[usage_line(1_792_159_477_767 + index, 1, 1, 1)]);
            let mut file = std::fs::File::create(&path).unwrap();
            file.write_all(&bytes).unwrap();
            paths.push(path);
        }
        let results = scan_chunk(&paths, 4);
        assert_eq!(results.len(), 6);
        assert!(results.iter().all(|(_, scan)| scan.is_ok()));
        let total: usize = results
            .iter()
            .map(|(_, scan)| scan.as_ref().unwrap().events.len())
            .sum();
        assert_eq!(total, 6);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn corrupted_stream_reports_error() {
        let scan = scan_reader(&b"not zstd"[..], "id");
        assert!(scan.is_err());
    }
}
