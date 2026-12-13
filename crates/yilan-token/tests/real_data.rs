//! 真机验收（默认忽略，手动跑）：
//!
//! ```bash
//! cargo test -p yilan-token --test real_data -- --ignored --nocapture
//! ```
//!
//! 打印文件数 / 事件数 / 四桶合计 / 缓存命中率 / 全量与增量耗时，并与 lead 的
//! 独立 Python 基准逐项对照。不会修改 `~/.dsh/sessions`。

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use yilan_core::token::{content_key, TokenRange as TokenRangeAlias, TokenUsage};
use yilan_store::Store;
use yilan_token::{discover, plan_changes, scan_chunk, ScanMark};

fn sessions_root() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .expect("需要 HOME");
    PathBuf::from(home).join(".dsh").join("sessions")
}

#[test]
#[ignore = "真机全量扫描，手动执行"]
fn full_scan_matches_baseline() {
    let root = sessions_root();
    let files = discover(&root).expect("发现会话文件");
    let total_files = files.len();
    let db_path = std::env::temp_dir().join(format!("yilan-token-real-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&db_path);
    let store = Store::open(&db_path).expect("打开临时库");

    let started = Instant::now();
    let mut usage_lines = 0u64;
    let mut bad_lines = 0u64;
    let mut interesting_lines = 0u64;
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut totals = TokenUsage::default();
    let mut sessions: HashSet<String> = HashSet::new();
    let mut errors = 0usize;
    let mut inserted_total = 0usize;

    for batch in files.chunks(64) {
        let paths: Vec<PathBuf> = batch.iter().map(|file| file.path.clone()).collect();
        for (path, result) in scan_chunk(&paths, 8) {
            let planned = batch
                .iter()
                .find(|file| file.path == path)
                .expect("批次内文件");
            match result {
                Ok(scan) => {
                    usage_lines += scan.usage_lines;
                    bad_lines += scan.bad_lines;
                    interesting_lines += scan.interesting_lines;
                    for event in &scan.events {
                        seen_keys.insert(content_key(event));
                        totals.add(&event.usage);
                        sessions.insert(event.session_id.clone());
                    }
                    inserted_total += store.insert_token_events(&scan.events).unwrap();
                    store
                        .record_scan(
                            &planned.path.to_string_lossy(),
                            Some(&scan.session_id),
                            planned.size,
                            planned.mtime_ms,
                            0,
                        )
                        .unwrap();
                }
                Err(err) => {
                    errors += 1;
                    eprintln!("扫描失败：{err}");
                }
            }
        }
    }
    let full_elapsed = started.elapsed();
    let db_count = store.token_event_count().unwrap();

    // 增量：同一份 size + mtime 应当零变更。
    let mut marks = std::collections::HashMap::<String, ScanMark>::new();
    for (path, record) in store.scan_marks().unwrap() {
        marks.insert(
            path,
            ScanMark {
                size: record.size,
                mtime_ms: record.mtime_ms,
            },
        );
    }
    let incremental_started = Instant::now();
    let files_again = discover(&root).unwrap();
    let changes = plan_changes(&files_again, &marks);
    let incremental_elapsed = incremental_started.elapsed();

    let denominator = totals.cache_read + totals.uncached_in;
    let hit_rate = if denominator == 0 {
        0.0
    } else {
        totals.cache_read as f64 / denominator as f64 * 100.0
    };

    println!("files={total_files}");
    println!("interesting_lines={interesting_lines}");
    println!("usage_lines={usage_lines}");
    println!("unique_keys={}", seen_keys.len());
    println!("inserted_total={inserted_total}");
    println!("db_count={db_count}");
    println!("sessions={}", sessions.len());
    println!("uncached_in={}", totals.uncached_in);
    println!("output={}", totals.output);
    println!("cache_read={}", totals.cache_read);
    println!("cache_write={}", totals.cache_write);
    println!("total_tokens={}", totals.total());
    println!("hit_rate={hit_rate:.4}%");
    println!("bad_lines={bad_lines}");
    println!("scan_errors={errors}");
    println!("full_elapsed_ms={}", full_elapsed.as_millis());
    println!("incremental_changes={}", changes.len());
    println!("incremental_elapsed_ms={}", incremental_elapsed.as_millis());

    assert_eq!(
        seen_keys.len(),
        db_count as usize,
        "内容键去重数与库内事件数应一致"
    );
    assert_eq!(inserted_total, db_count as usize, "重复键不应重复计数");
    // 扫描期间正在写入的会话文件（包括跑测试的 agent 自己）会变，属预期。
    assert!(
        changes.len() <= 8,
        "只允许正在写入的文件变化，实际 {}",
        changes.len()
    );
    assert!(incremental_elapsed.as_millis() < 5_000, "增量无变更应 < 5s");
    assert!(total_files > 0);

    // ---- 端到端 JSON 形状自查（与 ui/src/lib/token/types.ts 对照）----
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let events = store
        .token_events_since(yilan_core::token::windows::load_start_ms(now))
        .unwrap();
    let snapshot = yilan_core::token::snapshot(
        yilan_core::token::TokenRange::Today,
        yilan_core::token::TokenDimension::Project,
        now,
        &events,
    );
    let value = serde_json::to_value(&snapshot).unwrap();
    let keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    println!("snapshot_keys={keys:?}");
    println!("snapshot_range={}", snapshot.range);
    println!("today_total={}", snapshot.totals.usage.total());
    println!("today_requests={}", snapshot.totals.requests);
    println!("today_hit_rate={:?}", snapshot.cache_hit_rate);
    println!(
        "today_top_project={:?}",
        snapshot.distro.first().map(|row| (&row.label, row.share))
    );
    let series_empty = snapshot
        .series
        .iter()
        .filter(|bucket| bucket.usage.is_none())
        .count();
    println!(
        "today_series_len={} empty_buckets={series_empty}",
        snapshot.series.len()
    );
    assert_eq!(snapshot.range, "today");
    assert_eq!(snapshot.series.len(), 24);
    assert!(snapshot.distro.iter().all(|row| row.share <= 1.0));
    assert!(snapshot.distro.iter().map(|row| row.share).sum::<f64>() <= 1.0);

    let now_dim = yilan_core::token::TokenDimension::Model;
    let by_model = yilan_core::token::snapshot(TokenRangeAlias::Days7, now_dim, now, &events);
    println!(
        "week_range={} top_model={:?}",
        by_model.range,
        by_model.distro.first().map(|row| row.label.clone())
    );
    assert_eq!(by_model.range, "days7");
    assert_eq!(by_model.dimension, "model");

    for (range, label) in [
        (yilan_core::token::TokenRange::Today, "today"),
        (yilan_core::token::TokenRange::Days7, "days7"),
    ] {
        let cache = yilan_core::token::detail(
            yilan_core::token::DetailKind::parse(Some("cache")),
            range,
            now,
            &events,
            None,
        );
        if let yilan_core::token::TokenDetail::Cache(cache) = cache {
            println!(
                "cache_{label}: total_buckets={} valid_buckets={} labels0={:?} labels_len={}",
                cache.total_buckets,
                cache.valid_buckets,
                cache.labels.first(),
                cache.labels.len()
            );
        }
    }

    for kind in ["cache", "bucket", "hourly", "trend"] {
        let detail = yilan_core::token::detail(
            yilan_core::token::DetailKind::parse(Some(kind)),
            yilan_core::token::TokenRange::Today,
            now,
            &events,
            None,
        );
        let value = serde_json::to_value(&detail).unwrap();
        let keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        println!("detail_{kind}_keys={keys:?}");
    }

    drop(store);
    let _ = std::fs::remove_file(&db_path);
}
