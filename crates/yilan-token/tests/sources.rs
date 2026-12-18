//! 多源端到端：隔离 HOME 夹具 → 发现 → 扫描 → Store → 快照；以及旧库幂等。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::token::{
    snapshot_with, snapshot_with_source, TokenDimension, TokenRange, TokenSource, TokenSourceRow,
    TokenUsage,
};
use yilan_store::Store;
use yilan_token::{discover_all, scan_sources_chunk, FileScan, SessionFile, SourceRoots};

/// 2026-12-13 20:08:58 +08:00
const NOW: i64 = 1_797_163_738_000;
const CLAUDE_TS: &str = "2026-12-13T12:00:00.000Z";
const CODEX_META_TS: &str = "2026-12-13T11:00:00.000Z";
const CODEX_T1_TS: &str = "2026-12-13T11:00:02.000Z";
const CODEX_T2_TS: &str = "2026-12-13T11:00:04.000Z";
const CODEX_TURN_TS: &str = "2026-12-13T11:00:01.000Z";

struct TempHome(PathBuf);

impl TempHome {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "yilan-sources-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn zstd_lines(lines: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in lines {
        let mut payload = line.clone();
        payload.push('\n');
        out.extend(zstd::encode_all(payload.as_bytes(), 3).unwrap());
    }
    out
}

fn dsh_line(ts: i64, uncached: u64, output: u64, cache_read: u64) -> String {
    format!(
        r#"{{"type":"assistant/message","seq":1,"time":{ts},"data":{{"message":{{"source":{{"provider":"deepseek-account","model":"deepseek-flash"}}}},"usage":{{"inputTokens":{uncached},"outputTokens":{output},"cacheReadTokens":{cache_read},"cacheWriteTokens":0}}}}}}"#
    )
}

fn claude_line(id: &str, output: u64) -> String {
    format!(
        r#"{{"cwd":"/Users/demo/claude-app","sessionId":"cc-sess-1","type":"assistant","message":{{"id":"{id}","role":"assistant","model":"claude-sonnet-4-5","usage":{{"input_tokens":100,"cache_creation_input_tokens":30,"cache_read_input_tokens":1000,"output_tokens":{output}}}}},"timestamp":"{CLAUDE_TS}"}}"#
    )
}

fn codex_count(ts: &str, input: u64, cached: u64, output: u64) -> String {
    format!(
        r#"{{"timestamp":"{ts}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output},"reasoning_output_tokens":0,"total_tokens":{total}}}}}}}}}"#,
        total = input + output
    )
}

/// 造七家夹具：DSH（zstd 多帧）、Claude Code（含重复 message.id 与坏行）、Codex（累计两拍）、
/// OpenCode（storage JSON + session cwd hint）、Gemini CLI（JSONL 同 id 替换）、
/// Copilot CLI（session-state 收据 + 复制件 + shutdown）、OpenClaw（model_change + 重复 id）。
fn write_fixture(home: &Path) {
    let _ = fs::remove_dir_all(home);
    fs::create_dir_all(home).unwrap();
    // DSH
    let dsh_dir = home
        .join(".dsh")
        .join("sessions")
        .join("--Users-demo-dsh--")
        .join("dsh-sess-1");
    fs::create_dir_all(&dsh_dir).unwrap();
    let session = r#"{"type":"session","version":4,"id":"dsh-sess-1","cwd":"/Users/demo/dsh-app"}"#
        .to_string();
    let bytes = zstd_lines(&[
        session,
        dsh_line(NOW - 3_600_000, 1_000, 500, 20_000),
        r#"{"type":"assistant/message", broken"#.to_string(),
    ]);
    fs::write(dsh_dir.join("session.jsonl.zstd"), bytes).unwrap();
    // Claude Code（同一 message.id 写两行：取用量更大的 output=50；另有一行坏 JSON）
    let claude = home
        .join(".claude")
        .join("projects")
        .join("-Users-demo-claude-app");
    fs::create_dir_all(&claude).unwrap();
    fs::write(
        claude.join("cc-sess-1.jsonl"),
        format!(
            "{}\n{}\n{}\n{{broken\n{}",
            claude_line("msg_1", 40),
            claude_line("msg_1", 50),
            r#"{"cwd":"/Users/demo/claude-app","type":"user","message":{"role":"user","content":"hi"}}"#,
            // Claude 2：定价表里没有的模型，未定价（用 json! 避免手写转义）
            serde_json::json!({
                "cwd": "/Users/demo/claude-app",
                "sessionId": "cc-sess-2",
                "type": "assistant",
                "message": {
                    "id": "msg_2",
                    "role": "assistant",
                    "model": "claude-opus-4-1",
                    "usage": { "input_tokens": 7, "output_tokens": 3 }
                },
                "timestamp": CLAUDE_TS
            }),
        )
        .as_bytes(),
    )
    .unwrap();
    // Codex
    let codex = home
        .join(".codex")
        .join("sessions")
        .join("2026")
        .join("12")
        .join("13");
    fs::create_dir_all(&codex).unwrap();
    let lines = [
        format!(
            r#"{{"timestamp":"{CODEX_META_TS}","type":"session_meta","payload":{{"id":"codex-sess-1","cwd":"/Users/demo/codex-app","model_provider":"openai"}}}}"#
        ),
        format!(
            r#"{{"timestamp":"{CODEX_TURN_TS}","type":"turn_context","payload":{{"cwd":"/Users/demo/codex-app","model":"deepseek-v4-flash"}}}}"#
        ),
        codex_count(CODEX_T1_TS, 240, 40, 20),
        codex_count(CODEX_T1_TS, 240, 40, 20),
        codex_count(CODEX_T2_TS, 300, 100, 30),
    ];
    fs::write(
        codex.join("rollout-2026-12-13T11-00-00-codex.jsonl"),
        lines.join("\n") + "\n",
    )
    .unwrap();
    // OpenCode
    let storage = home
        .join(".local")
        .join("share")
        .join("opencode")
        .join("storage");
    fs::create_dir_all(storage.join("message").join("ses_1")).unwrap();
    fs::create_dir_all(storage.join("session").join("proj_1")).unwrap();
    fs::write(
        storage.join("session").join("proj_1").join("ses_1.json"),
        r#"{"id":"ses_1","directory":"/Users/demo/opencode-app"}"#,
    )
    .unwrap();
    fs::write(
        storage.join("message").join("ses_1").join("msg_a.json"),
        r#"{"id":"msg_a","sessionID":"ses_1","role":"assistant","providerID":"anthropic","modelID":"claude-sonnet-4-5","time":{"created":1797159738000,"completed":1797159739000},"tokens":{"input":30,"output":10,"reasoning":5,"cache":{"read":50,"write":5}}}"#,
    )
    .unwrap();
    fs::write(
        storage.join("message").join("ses_1").join("msg_user.json"),
        r#"{"id":"msg_user","sessionID":"ses_1","role":"user","time":{"created":1797159738000}}"#,
    )
    .unwrap();
    // Gemini CLI（JSONL）：同一 id 写两行，后一条替换前一条。
    let gemini = home.join(".gemini").join("tmp").join("proj").join("chats");
    fs::create_dir_all(&gemini).unwrap();
    fs::write(
        gemini.join("session-gemini-1.jsonl"),
        [
            r#"{"sessionId":"gemini-sess-1","startTime":"2026-12-13T11:40:00.000Z"}"#,
            r#"{"id":"g-1","timestamp":"2026-12-13T11:40:10.000Z","type":"gemini","model":"gemini-3-flash-preview","tokens":{"input":100,"output":20,"cached":40,"thoughts":5,"tool":2,"total":127}}"#,
            r#"{"id":"g-1","timestamp":"2026-12-13T11:40:10.000Z","type":"gemini","model":"gemini-3-flash-preview","tokens":{"input":100,"output":30,"cached":40,"thoughts":5,"tool":2,"total":137}}"#,
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    // GitHub Copilot CLI：收据 + 同 accounting 复制件 + shutdown 累计快照。
    let copilot = home
        .join(".copilot")
        .join("session-state")
        .join("copilot-sess-1");
    fs::create_dir_all(&copilot).unwrap();
    fs::write(
        copilot.join("events.jsonl"),
        [
            r#"{"type":"session.usage_record","id":"r1","timestamp":"2026-12-13T11:41:00.000Z","data":{"usage":{"model":"claude-sonnet-4-5-1m","inputTokens":1000,"outputTokens":200,"cacheReadTokens":300,"cacheWriteTokens":50,"reasoningTokens":40,"accounting":{"sourceSessionId":"copilot-sess-1","sequence":7}}}}"#,
            r#"{"type":"session.usage_record","id":"r1-copy","timestamp":"2026-12-13T11:41:00.000Z","data":{"usage":{"model":"claude-sonnet-4-5-1m","inputTokens":1000,"outputTokens":200,"cacheReadTokens":300,"cacheWriteTokens":50,"reasoningTokens":40,"accounting":{"sourceSessionId":"copilot-sess-1","sequence":7}}}}"#,
            r#"{"type":"session.shutdown","timestamp":"2026-12-13T11:42:00.000Z","data":{"modelMetrics":{"claude-sonnet-4-5":{"usage":{"inputTokens":9,"outputTokens":9}}}}}"#,
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    // OpenClaw：model_change 决定 model/provider，同 id 重复只计一次。
    let openclaw = home
        .join(".openclaw")
        .join("agents")
        .join("main")
        .join("sessions");
    fs::create_dir_all(&openclaw).unwrap();
    let openclaw_line = r#"{"type":"message","id":"oc-1","message":{"role":"assistant","usage":{"input":1660,"output":55,"cacheRead":108928,"cacheWrite":20,"totalTokens":110663},"timestamp":1797162000000}}"#;
    fs::write(
        openclaw.join("abc.jsonl"),
        [
            r#"{"type":"model_change","provider":"openai-codex","modelId":"gpt-5.2"}"#.to_string(),
            openclaw_line.to_string(),
            openclaw_line.to_string(),
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
}

fn scan_all(home: &Path) -> (SourceRoots, Vec<SessionFile>, Vec<(PathBuf, FileScan)>) {
    let roots = SourceRoots::from_home(home);
    let files = discover_all(&roots);
    let results = scan_sources_chunk(&files, 4);
    assert_eq!(results.len(), files.len());
    let scans = results
        .into_iter()
        .map(|(path, result)| (path, result.expect("夹具不应扫描失败")))
        .collect();
    (roots, files, scans)
}

fn find_source<'a>(rows: &'a [TokenSourceRow], source: &str) -> &'a TokenSourceRow {
    rows.iter()
        .find(|row| row.source == source)
        .unwrap_or_else(|| panic!("缺来源 {source}: {rows:?}"))
}

#[test]
fn seven_sources_scan_into_store_and_snapshot_filters_by_source() {
    let home = TempHome::new("e2e");
    write_fixture(&home.0);
    let (_roots, files, scans) = scan_all(&home.0);
    // 发现 7 家（DSH 1 + Claude 1 + Codex 1 + OpenCode 2 + Gemini 1 + Copilot 1 + OpenClaw 1）。
    assert_eq!(files.len(), 8, "发现文件：{files:?}");
    assert!(files.iter().any(|file| file.source == TokenSource::Dsh));
    assert!(files
        .iter()
        .any(|file| file.source == TokenSource::ClaudeCode));
    assert!(files.iter().any(|file| file.source == TokenSource::Codex));
    assert_eq!(
        files
            .iter()
            .filter(|file| file.source == TokenSource::OpenCode)
            .count(),
        2
    );
    for source in [
        TokenSource::Gemini,
        TokenSource::Copilot,
        TokenSource::OpenClaw,
    ] {
        assert_eq!(
            files.iter().filter(|file| file.source == source).count(),
            1,
            "{source:?} 发现 1 个文件"
        );
    }

    let store_dir = TempHome::new("db");
    let db = store_dir.0.join("clipboard.db");
    let store = Store::open(&db).unwrap();
    let mut inserted = 0usize;
    for (path, scan) in &scans {
        if scan.events.is_empty() {
            // OpenCode 的 user 消息文件合法存在但不产生用量事件。
            assert!(
                path.ends_with("msg_user.json"),
                "{} 不应 0 事件",
                path.display()
            );
            continue;
        }
        inserted += store.insert_token_events(&scan.events).unwrap();
    }
    // 事件数：DSH 1 + Claude 2 + Codex 2 + OpenCode 1 + Gemini 1 + Copilot 1 + OpenClaw 1 = 9
    assert_eq!(inserted, 9, "按源事件数");
    let events = store.token_events_since(NOW - 2 * 86_400_000).unwrap();
    assert_eq!(events.len(), 9);
    let claude_event = events
        .iter()
        .find(|event| event.session_id == "cc-sess-1")
        .unwrap();
    assert_eq!(claude_event.provider, "@claude-code/anthropic");
    assert_eq!(claude_event.usage.output, 50);
    assert_eq!(claude_event.cwd, "/Users/demo/claude-app");
    let opencode_event = events
        .iter()
        .find(|event| event.session_id == "ses_1")
        .unwrap();
    assert_eq!(opencode_event.cwd, "/Users/demo/opencode-app");

    let table = yilan_core::token::cost::PriceTable::embedded();
    let snap = snapshot_with(
        TokenRange::Today,
        TokenDimension::Project,
        NOW,
        &events,
        &table,
    );
    assert_eq!(snap.source, "all");
    assert_eq!(snap.sources.len(), 7, "七家都在窗口内：{:?}", snap.sources);
    let dsh = find_source(&snap.sources, "dsh");
    assert_eq!(
        dsh.totals.usage,
        TokenUsage {
            uncached_in: 1_000,
            output: 500,
            cache_read: 20_000,
            cache_write: 0
        }
    );
    let claude = find_source(&snap.sources, "claude-code");
    assert_eq!(claude.label, "Claude Code");
    // cc-sess-1：100 in / 50 out / 1000 cache_read / 30 cache_write；cc-sess-2：7 / 3 / 0 / 0
    assert_eq!(
        claude.totals.usage,
        TokenUsage {
            uncached_in: 107,
            output: 53,
            cache_read: 1_000,
            cache_write: 30
        }
    );
    assert_eq!(claude.totals.requests, 2);
    assert_eq!(claude.sessions, 2);
    // 全量快照生效后 claude-sonnet-4-5 可定价；claude-opus-4-1 仍不在表内，
    // 所以 cc-sess-2 仍未定价、cc-sess-1 已定价。
    assert!(
        claude.cost.is_some(),
        "claude-sonnet-4-5 在全量快照内应可定价"
    );
    assert_eq!(claude.unpriced_requests, 1);
    assert!((claude.cost.unwrap() - 0.0014625).abs() < 1e-12);
    let codex = find_source(&snap.sources, "codex");
    assert_eq!(
        codex.totals.usage,
        TokenUsage {
            uncached_in: 200,
            output: 30,
            cache_read: 100,
            cache_write: 0
        }
    );
    assert_eq!(codex.totals.requests, 2, "累计差值：两拍各一条");
    assert!(
        codex.cost.is_some(),
        "codex 夹具模型 deepseek-v4-flash 命中定价表"
    );
    let opencode = find_source(&snap.sources, "opencode");
    assert_eq!(
        opencode.totals.usage,
        TokenUsage {
            uncached_in: 30,
            output: 15,
            cache_read: 50,
            cache_write: 5
        }
    );
    assert_eq!(opencode.totals.requests, 1);
    assert!(
        opencode.cost.is_some(),
        "opencode 的 claude-sonnet-4-5 已在快照内"
    );

    // 全量合计 = 各来源之和
    let sum: u64 = snap
        .sources
        .iter()
        .map(|row| row.totals.usage.total())
        .sum();
    assert_eq!(snap.totals.usage.total(), sum);
    assert_eq!(snap.totals.requests, 9);

    let gemini = find_source(&snap.sources, "gemini");
    assert_eq!(gemini.label, "Gemini CLI");
    assert_eq!(
        gemini.totals.usage,
        TokenUsage {
            uncached_in: 62,
            output: 35,
            cache_read: 40,
            cache_write: 0
        },
        "gemini-3-flash-preview：同 id 取后一条，tool 入 input、thoughts 入 output"
    );
    assert_eq!(gemini.totals.requests, 1);
    let copilot = find_source(&snap.sources, "copilot");
    assert_eq!(copilot.label, "GitHub Copilot CLI");
    assert_eq!(
        copilot.totals.usage,
        TokenUsage {
            uncached_in: 650,
            output: 200,
            cache_read: 300,
            cache_write: 50
        },
        "Copilot 收据：input 扣掉缓存读写"
    );
    assert_eq!(copilot.totals.requests, 1, "复制件与 shutdown 不重复计");
    let openclaw = find_source(&snap.sources, "openclaw");
    assert_eq!(openclaw.label, "OpenClaw");
    assert_eq!(
        openclaw.totals.usage,
        TokenUsage {
            uncached_in: 1660,
            output: 55,
            cache_read: 108_928,
            cache_write: 20
        }
    );
    assert_eq!(openclaw.totals.requests, 1);
    let openclaw_event = events
        .iter()
        .find(|event| event.session_id == "abc")
        .unwrap();
    assert_eq!(openclaw_event.provider, "@openclaw/openai-codex");
    assert_eq!(openclaw_event.model, "gpt-5.2");

    // 按来源筛选：只改 totals/序列/分布；sources 汇总仍覆盖七家。
    let filtered = snapshot_with_source(
        TokenRange::Today,
        TokenDimension::Model,
        NOW,
        &events,
        &table,
        Some(TokenSource::ClaudeCode),
    );
    assert_eq!(filtered.source, "claude-code");
    assert_eq!(filtered.totals, claude.totals);
    assert_eq!(filtered.sources.len(), 7);
    assert_eq!(filtered.totals.requests, 2);
    assert!(
        filtered
            .distro
            .iter()
            .all(|row| row.key == "anthropic:claude-sonnet-4-5"
                || row.key == "anthropic:claude-opus-4-1"),
        "模型 key 不应带 @source 前缀: {:?}",
        filtered.distro
    );
    // 全量快照覆盖 claude-sonnet-4-5；claude-opus-4-1 仍显式未定价。
    assert_eq!(
        filtered.unpriced_models,
        vec!["claude-opus-4-1".to_string()]
    );
    let codex_only = snapshot_with_source(
        TokenRange::Today,
        TokenDimension::Model,
        NOW,
        &events,
        &table,
        Some(TokenSource::Codex),
    );
    assert_eq!(codex_only.totals, codex.totals);
    assert!(
        codex_only.unpriced_models.is_empty(),
        "codex 模型应已定价: {:?}",
        codex_only.unpriced_models
    );
    assert!(codex_only.cost.is_some());
    assert!(codex_only.sources.iter().all(|row| row.totals.requests > 0));

    // 重复扫描同样内容：content_key 去重，再插入 0 条。
    let (_, _, rescans) = scan_all(&home.0);
    let mut again = 0usize;
    for (_, scan) in &rescans {
        again += store.insert_token_events(&scan.events).unwrap();
    }
    assert_eq!(again, 0, "二次扫描必须全部去重");
    assert_eq!(store.token_event_count().unwrap(), 9);

    // 空来源根 / 不存在的目录静默跳过。
    let missing_roots = SourceRoots::from_home(&home.0.join("no-such-home"));
    assert!(discover_all(&missing_roots).is_empty());
    assert!(!missing_roots.any_present());
}

#[test]
fn legacy_dsh_row_stays_dsh_and_store_migration_is_idempotent() {
    use yilan_core::token::{content_key, source_of, TokenEvent};
    let dir = TempHome::new("legacy");
    let db = dir.0.join("clipboard.db");
    let legacy = TokenEvent {
        session_id: "old-dsh".to_string(),
        cwd: "/Users/demo/old".to_string(),
        provider: "deepseek-account".to_string(),
        model: "deepseek-flash".to_string(),
        ts_ms: NOW - 1_000_000,
        usage: TokenUsage {
            uncached_in: 10,
            output: 5,
            cache_read: 100,
            cache_write: 0,
        },
    };
    let claude = TokenEvent {
        session_id: "cc-1".to_string(),
        cwd: "/Users/demo/cc".to_string(),
        provider: "@claude-code/anthropic".to_string(),
        model: "claude-sonnet-4-5".to_string(),
        ts_ms: NOW - 2_000_000,
        usage: TokenUsage {
            uncached_in: 7,
            output: 3,
            cache_read: 0,
            cache_write: 0,
        },
    };
    assert_ne!(content_key(&legacy), content_key(&claude));
    {
        let store = Store::open(&db).unwrap();
        assert_eq!(
            store
                .insert_token_events(&[legacy.clone(), claude.clone()])
                .unwrap(),
            2
        );
    }
    // 旧库（已有数据）重复打开：迁移幂等、版本不变、行不丢。
    let first_version;
    {
        let store = Store::open(&db).unwrap();
        first_version = store.schema_version().unwrap();
        assert_eq!(store.token_event_count().unwrap(), 2);
        // 再次插入旧数据：同 content_key 被忽略（去重）。
        assert_eq!(
            store
                .insert_token_events(std::slice::from_ref(&legacy))
                .unwrap(),
            0
        );
    }
    let store = Store::open(&db).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        first_version,
        "二次打开 schema 不变"
    );
    let events = store.token_events_since(0).unwrap();
    assert_eq!(events.len(), 2);
    let old = events
        .iter()
        .find(|event| event.session_id == "old-dsh")
        .unwrap();
    assert_eq!(old.provider, "deepseek-account", "旧行 provider 原样保留");
    assert_eq!(source_of(old), TokenSource::Dsh, "旧 DSH 行推断为 dsh");
    let cc = events
        .iter()
        .find(|event| event.session_id == "cc-1")
        .unwrap();
    assert_eq!(source_of(cc), TokenSource::ClaudeCode);
    // 快照：旧 DSH 行与新 Claude 行分别汇总，不混。
    let snap = snapshot_with_source(
        TokenRange::Today,
        TokenDimension::Project,
        NOW,
        &events,
        &yilan_core::token::cost::PriceTable::embedded(),
        Some(TokenSource::Dsh),
    );
    assert_eq!(snap.source, "dsh");
    assert_eq!(snap.totals.requests, 1);
    assert_eq!(snap.totals.usage.uncached_in, 10);
    assert_eq!(snap.sources.len(), 2);
    let dsh = find_source(&snap.sources, "dsh");
    assert!(
        dsh.cost.is_some(),
        "旧 DSH 模型 deepseek-flash 仍按模型定价"
    );
    let claude = find_source(&snap.sources, "claude-code");
    assert!(claude.cost.is_some());
    assert_eq!(claude.unpriced_requests, 0);
}
