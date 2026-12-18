//! 多源 Token 索引编排（不依赖 Tauri；GUI 后台线程与 CLI 首次播种共用）。
//!
//! 来源发现 / 解析 / 口径都在 `yilan-token` 与 `yilan-core`，这里只做「发现 → 增量 →
//! 并行扫描 → 写库 → 记扫描标记」。目录缺失静默跳过。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use yilan_core::settings2::SettingsV2;
use yilan_store::{ScanRecord, Store};
use yilan_token::{
    discover_all, plan_changes, scan_sources_chunk, FileScan, ScanMark, SessionFile, SourceRoots,
};

/// 每批并行扫描的文件数（同时决定 GUI 进度事件密度）。
pub const BATCH_FILES: usize = 64;
pub const MAX_THREADS: usize = 8;
/// CLI 首次播种的上限：最多文件数 / 墙钟预算 / 单文件大小。
pub const SEED_MAX_FILES: usize = 256;
pub const SEED_BUDGET: Duration = Duration::from_secs(8);
pub const SEED_MAX_FILE_BYTES: i64 = 64 * 1024 * 1024;
/// `token_scan` 哨兵行：CLI 播种只尝试一次，二次调用必须走缓存。
pub const SEED_MARKER: &str = "cli:source-seed";

/// 从 `HOME` 派生七家来源根（缺失环境变量 → 全部 None，发现时静默跳过）。
pub fn roots_from_env() -> SourceRoots {
    let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
    else {
        return SourceRoots::default();
    };
    let mut roots = SourceRoots::from_home(Path::new(&home));
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        roots.opencode_storage = Some(PathBuf::from(xdg).join("opencode").join("storage"));
    }
    roots
}

/// 把设置里的来源启用 / 根目录覆写应用到默认七家根（索引线程与 CLI 播种共用）。
pub fn effective_roots(base: SourceRoots, settings: &SettingsV2) -> SourceRoots {
    base.apply_settings(&settings.token, &settings.harness)
}

/// 从磁盘设置文件派生生效来源根（CLI 无 Tauri state 时使用；文件缺失 → 默认设置）。
pub fn configured_roots_from_env() -> SourceRoots {
    let settings = yilan_platform::paths::settings_path()
        .map(|path| crate::settings::read_settings(&path))
        .unwrap_or_default();
    effective_roots(roots_from_env(), &settings)
}

/// 四源一起发现（无目录 / 不可读 → 对应来源静默跳过，不返回 Err）。
pub fn discover_sources(roots: &SourceRoots) -> Vec<SessionFile> {
    discover_all(roots)
}

pub fn known_marks(marks: HashMap<String, ScanRecord>) -> HashMap<String, ScanMark> {
    marks
        .into_iter()
        .map(|(path, record)| {
            (
                path,
                ScanMark {
                    size: record.size,
                    mtime_ms: record.mtime_ms,
                },
            )
        })
        .collect()
}

/// 写入一个已扫描文件的事件与扫描标记（用发现时的 size / mtime 记账，增长中的文件下轮重扫）。
pub fn persist(
    store: &Store,
    planned: &SessionFile,
    scan: &FileScan,
    now_ms: i64,
) -> Result<(), String> {
    store
        .insert_token_events(&scan.events)
        .map_err(|err| err.to_string())?;
    store
        .record_scan(
            &planned.path.to_string_lossy(),
            Some(&scan.session_id),
            planned.size,
            planned.mtime_ms,
            now_ms,
        )
        .map_err(|err| err.to_string())
}

pub fn scan_threads() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(4)
        .min(MAX_THREADS)
}

/// 增量扫描的公共入口：给定 roots，返回（发现的文件, 需要重扫的文件）。
pub fn plan(
    store: &Store,
    roots: &SourceRoots,
) -> Result<(Vec<SessionFile>, Vec<SessionFile>), String> {
    let files = discover_sources(roots);
    let marks = store.scan_marks().map_err(|err| err.to_string())?;
    let known = known_marks(marks);
    let changes = plan_changes(&files, &known);
    Ok((files, changes))
}

/// CLI 首次播种：仅当「DB 文件已存在 + 0 事件 + 无任何扫描标记 + 至少一个来源目录存在」时触发。
///
/// 有上限：最多 `SEED_MAX_FILES` 个文件、`SEED_BUDGET` 墙钟预算、跳过 > `SEED_MAX_FILE_BYTES`
/// 的文件。结束后无论是否扫到事件都写 `SEED_MARKER` 哨兵 → **第二次调用一定走缓存**。
/// 返回是否执行了播种。
pub fn ensure_seeded(db_path: &Path, now_ms: i64) -> Result<bool, String> {
    if !db_path.is_file() {
        return Ok(false);
    }
    // 与 GUI 索引线程同一口径：只播种已启用来源，rootPath / harness 覆写生效。
    let roots = configured_roots_from_env();
    if !roots.any_present() {
        return Ok(false);
    }
    seed_with_roots(&roots, db_path, now_ms)
}

fn seed_with_roots(roots: &SourceRoots, db_path: &Path, now_ms: i64) -> Result<bool, String> {
    if !roots.any_present() {
        return Ok(false);
    }
    let store = Store::open(db_path).map_err(|err| err.to_string())?;
    if store.token_event_count().map_err(|err| err.to_string())? > 0 {
        return Ok(false);
    }
    if !store
        .scan_marks()
        .map_err(|err| err.to_string())?
        .is_empty()
    {
        // 已经播种过，或 GUI 已索引过（哪怕 0 事件）→ 走缓存。
        return Ok(false);
    }
    let files = discover_sources(roots);
    let started = Instant::now();
    let threads = scan_threads();
    let mut scanned = 0usize;
    for batch in files.chunks(BATCH_FILES) {
        if started.elapsed() >= SEED_BUDGET || scanned >= SEED_MAX_FILES {
            break;
        }
        let remaining = SEED_MAX_FILES - scanned;
        let batch: Vec<SessionFile> = batch
            .iter()
            .filter(|file| file.size <= SEED_MAX_FILE_BYTES)
            .take(remaining)
            .cloned()
            .collect();
        if batch.is_empty() {
            continue;
        }
        for (path, result) in scan_sources_chunk(&batch, threads) {
            scanned = scanned.saturating_add(1);
            let Some(planned) = batch.iter().find(|file| file.path == path) else {
                continue;
            };
            if let Ok(scan) = result {
                if let Err(err) = persist(&store, planned, &scan, now_ms) {
                    eprintln!("yilan: token 播种写入失败 {err}");
                }
            }
        }
    }
    // 哨兵：即使 0 事件也记为已尝试，二次 `--cli token` 只读缓存。
    store
        .record_scan(SEED_MARKER, None, 0, 0, now_ms)
        .map_err(|err| err.to_string())?;
    Ok(true)
}

/// 仅测试用：指定 HOME 的首次播种（不读进程环境）。
#[cfg(test)]
pub fn ensure_seeded_home(home: &Path, db_path: &Path, now_ms: i64) -> Result<bool, String> {
    seed_with_roots(&SourceRoots::from_home(home), db_path, now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use yilan_core::token::{source_of, TokenSource};

    fn temp(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "yilan-token-idx-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn seeds_once_from_isolated_home_then_second_call_uses_cache() {
        let home = temp("seed-home");
        let claude = home
            .join(".claude")
            .join("projects")
            .join("-Users-demo-app");
        fs::create_dir_all(&claude).unwrap();
        let line = serde_json::json!({
            "cwd": "/Users/demo/app",
            "sessionId": "cc-seed-1",
            "type": "assistant",
            "message": {
                "id": "msg_1",
                "model": "claude-sonnet-4-5",
                "usage": { "input_tokens": 11, "output_tokens": 7 }
            },
            "timestamp": "2026-12-13T12:00:00Z"
        })
        .to_string();
        fs::write(claude.join("cc-seed-1.jsonl"), format!("{line}\n")).unwrap();
        // 其它三家目录缺失：静默跳过。
        let db = home.join("clipboard.db");
        Store::open(&db).unwrap();
        let now = 1_797_163_738_000i64;

        assert!(ensure_seeded_home(&home, &db, now).unwrap(), "首次应播种");
        let store = Store::open(&db).unwrap();
        let events = store.token_events_since(0).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].session_id, "cc-seed-1");
        assert_eq!(source_of(&events[0]), TokenSource::ClaudeCode);
        assert!(store.scan_marks().unwrap().contains_key(SEED_MARKER));
        // 第二次：有事件且已有标记 → 不重新播种。
        assert!(!ensure_seeded_home(&home, &db, now).unwrap());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn zero_event_seed_is_still_marked_once() {
        let home = temp("seed-empty");
        let claude = home.join(".claude").join("projects").join("p");
        fs::create_dir_all(&claude).unwrap();
        // 合法 JSON 但只是 user 行 → 0 用量事件；哨兵仍须写入，二次调用不再播种。
        fs::write(
            claude.join("only-user.jsonl"),
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
        )
        .unwrap();
        let db = home.join("clipboard.db");
        Store::open(&db).unwrap();
        let now = 1_797_163_738_000i64;
        assert!(ensure_seeded_home(&home, &db, now).unwrap());
        let store = Store::open(&db).unwrap();
        assert_eq!(store.token_event_count().unwrap(), 0);
        assert!(store.scan_marks().unwrap().contains_key(SEED_MARKER));
        assert!(!ensure_seeded_home(&home, &db, now).unwrap());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn missing_db_or_missing_sources_do_not_seed() {
        let home = temp("seed-missing");
        let db = home.join("clipboard.db");
        // DB 文件不存在：CLI 走降级路径，不创建库。
        assert!(!ensure_seeded_home(&home, &db, 1).unwrap());
        assert!(!db.exists());
        // DB 存在但一个来源目录都没有：不播种、不写哨兵。
        Store::open(&db).unwrap();
        assert!(!ensure_seeded_home(&home, &db, 1).unwrap());
        assert!(Store::open(&db).unwrap().scan_marks().unwrap().is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn default_settings_seed_all_sources_and_disabled_or_overridden_source_is_respected() {
        use yilan_core::settings2::services::TokenSourceSettings;
        use yilan_core::settings2::SettingsV2;

        let now = 1_797_163_738_000i64;
        let claude_line = |session_id: &str, msg_id: &str| {
            serde_json::json!({
                "cwd": "/Users/demo/app",
                "sessionId": session_id,
                "type": "assistant",
                "message": {
                    "id": msg_id,
                    "model": "claude-sonnet-4-5",
                    "usage": { "input_tokens": 11, "output_tokens": 7 }
                },
                "timestamp": "2026-12-13T12:00:00Z"
            })
            .to_string()
        };

        // 1) 默认：四类来源都启用（取既有行为）→ 只有 claude 文件的 HOME 也会被播种。
        let home = temp("seed-settings-home");
        let claude = home.join(".claude").join("projects").join("p");
        fs::create_dir_all(&claude).unwrap();
        fs::write(
            claude.join("cc-settings-1.jsonl"),
            format!("{}\n", claude_line("cc-settings-1", "msg_settings_1")),
        )
        .unwrap();
        let db = home.join("clipboard.db");
        Store::open(&db).unwrap();
        let raw = SourceRoots::from_home(&home);
        let defaults = SettingsV2::default();
        let roots = effective_roots(raw.clone(), &defaults);
        assert_eq!(roots.claude_code, raw.claude_code, "claude-code 默认启用");
        assert!(seed_with_roots(&roots, &db, now).unwrap());
        let events = Store::open(&db).unwrap().token_events_since(0).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].session_id, "cc-settings-1");

        // 2) 显式禁用 claude-code → 默认目录存在也不播种、不写标记。
        let disabled_home = temp("seed-settings-disabled-home");
        let disabled_claude = disabled_home.join(".claude").join("projects").join("p");
        fs::create_dir_all(&disabled_claude).unwrap();
        fs::write(
            disabled_claude.join("cc-settings-2.jsonl"),
            format!("{}\n", claude_line("cc-settings-2", "msg_settings_2")),
        )
        .unwrap();
        let db_disabled = disabled_home.join("clipboard.db");
        Store::open(&db_disabled).unwrap();
        let mut disabled = SettingsV2::default();
        disabled.token.source.insert(
            "claude-code".into(),
            TokenSourceSettings {
                enabled: false,
                root_path: String::new(),
            },
        );
        let roots = effective_roots(SourceRoots::from_home(&disabled_home), &disabled);
        assert!(roots.claude_code.is_none());
        assert!(!seed_with_roots(&roots, &db_disabled, now).unwrap());
        assert_eq!(
            Store::open(&db_disabled)
                .unwrap()
                .token_event_count()
                .unwrap(),
            0
        );
        assert!(Store::open(&db_disabled)
            .unwrap()
            .scan_marks()
            .unwrap()
            .is_empty());

        // 3) rootPath 覆盖：空 HOME 默认 claude 目录不存在，指向自定义目录 → 从覆写目录播种。
        let empty_home = temp("seed-settings-empty-home");
        let custom = temp("seed-settings-custom-claude");
        fs::create_dir_all(&custom).unwrap();
        fs::write(
            custom.join("cc-settings-3.jsonl"),
            format!("{}\n", claude_line("cc-settings-3", "msg_settings_3")),
        )
        .unwrap();
        let db2 = empty_home.join("clipboard.db");
        Store::open(&db2).unwrap();
        let mut overridden = SettingsV2::default();
        overridden.token.source.insert(
            "claude-code".into(),
            TokenSourceSettings {
                enabled: true,
                root_path: custom.to_string_lossy().into_owned(),
            },
        );
        let roots = effective_roots(SourceRoots::from_home(&empty_home), &overridden);
        assert_eq!(roots.claude_code.as_deref(), Some(custom.as_path()));
        assert!(seed_with_roots(&roots, &db2, now).unwrap());
        let events = Store::open(&db2).unwrap().token_events_since(0).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].session_id, "cc-settings-3");

        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&disabled_home);
        let _ = fs::remove_dir_all(&empty_home);
        let _ = fs::remove_dir_all(&custom);
    }
}
