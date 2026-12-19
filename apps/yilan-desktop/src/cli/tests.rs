//! CLI 单测：参数解析、未知命令报错、JSON 形状、缺失数据的降级。

use super::*;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use yilan_core::clipboard::{ClipDraft, ClipKind, SearchMode, SECRET_MASK};
use yilan_core::metrics::{HistoryRange, MetricHistorySample};
use yilan_core::network::TrafficBaseline;
use yilan_core::network_history::NetworkHistorySample;
use yilan_core::settings::Settings;
use yilan_platform::paths;
use yilan_store::Store;

fn args(raw: &[&str]) -> Vec<String> {
    raw.iter().map(|item| item.to_string()).collect()
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("yilan-cli-{tag}-{nanos}"));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn no_cli_flag_means_gui_launch() {
    assert_eq!(parse_args(args(&[])).unwrap(), None);
    assert_eq!(parse_args(args(&["-psn_0_12345"])).unwrap(), None);
}

#[test]
fn parses_all_whitelisted_commands() {
    for (raw, expected) in [
        ("status", Command::Status),
        ("token", Command::Token),
        ("billing", Command::Billing),
        ("version", Command::Version),
        ("autostart", Command::Autostart),
        ("help", Command::Help),
    ] {
        let invocation = parse_args(args(&["--cli", raw])).unwrap().unwrap();
        assert_eq!(invocation.command, expected);
    }
    let inline = parse_args(args(&["--cli=version"])).unwrap().unwrap();
    assert_eq!(inline.command, Command::Version);

    let autostart = parse_args(args(&["--cli", "autostart", "off"]))
        .unwrap()
        .unwrap();
    assert_eq!(autostart.command, Command::Autostart);
    assert_eq!(autostart.args, vec!["off".to_string()]);
    assert!(COMMANDS.contains(&"autostart"));
    assert!(USAGE.contains("autostart [on|off]"));
}

#[test]
fn missing_unknown_and_extra_arguments_are_usage_errors() {
    let missing = parse_args(args(&["--cli"])).unwrap_err();
    assert_eq!(missing, CliError::MissingCommand);
    assert_eq!(missing.exit_code(), 2);
    assert!(missing.message().contains("--cli"));

    let unknown = parse_args(args(&["--cli", "nope"])).unwrap_err();
    assert_eq!(unknown, CliError::UnknownCommand("nope".to_string()));
    assert!(unknown.message().contains("nope"));

    let extra = parse_args(args(&["--cli", "status", "x"])).unwrap_err();
    assert_eq!(extra, CliError::ExtraArgument("x".to_string()));
}

#[test]
fn version_report_carries_compiled_version() {
    let text = to_json(&VersionReport {
        app: APP_NAME,
        version: VERSION,
    })
    .unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["app"], APP_NAME);
    assert_eq!(value["version"], VERSION);
}

#[test]
fn status_report_shape_survives_missing_files() {
    let dir = temp_dir("status-empty");
    let report = status_report(1_700_000_000_000, Some(&dir));
    let value = serde_json::to_value(&report).unwrap();
    for key in [
        "app",
        "version",
        "platform",
        "generated_ms",
        "config_dir",
        "settings",
        "traffic_baseline",
        "clipboard_db",
    ] {
        assert!(value.get(key).is_some(), "缺字段 {key}");
    }
    assert_eq!(value["settings"]["present"], false);
    assert!(value["traffic_baseline"].is_null());
    assert_eq!(value["clipboard_db"]["exists"], false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn status_report_reads_settings_and_traffic() {
    let dir = temp_dir("status-files");
    Settings::default()
        .save(&dir.join(paths::SETTINGS_FILE))
        .unwrap();
    let baseline = TrafficBaseline {
        date: 20_000,
        iface: "en0".to_string(),
        rx_base: 10,
        tx_base: 20,
    };
    baseline.save(&dir.join(paths::TRAFFIC_FILE)).unwrap();
    let report = status_report(1_700_000_000_000, Some(&dir));
    let value = serde_json::to_value(&report).unwrap();
    assert_eq!(value["settings"]["present"], true);
    assert_eq!(value["traffic_baseline"]["iface"], "en0");
    assert_eq!(value["traffic_baseline"]["rx_base"], 10);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn token_and_billing_degrade_without_database() {
    let dir = temp_dir("degrade");
    let missing = dir.join(paths::CLIPBOARD_DB);
    let token = token_report(1_700_000_000_000, Some(&missing));
    assert!(!token.available);
    assert_eq!(token.events, 0);
    let value = serde_json::to_value(&token).unwrap();
    assert_eq!(value["totals"]["today"]["requests"], 0);
    assert_eq!(value["totals"]["days7"]["usage"]["uncached_in"], 0);

    let billing = billing_report(1_700_000_000_000, Some(&missing));
    assert!(!billing.available);
    let value = serde_json::to_value(&billing).unwrap();
    assert_eq!(value["instances"].as_array().unwrap().len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn token_report_sums_events_inside_window() {
    let dir = temp_dir("token");
    let db = dir.join(paths::CLIPBOARD_DB);
    let store = Store::open(&db).unwrap();
    let now = 1_700_000_000_000i64;
    let event = yilan_core::token::TokenEvent {
        session_id: "s".to_string(),
        cwd: "/tmp/project".to_string(),
        provider: "dsh".to_string(),
        model: "m".to_string(),
        ts_ms: now - 1_000,
        usage: yilan_core::token::TokenUsage {
            uncached_in: 5,
            output: 3,
            cache_read: 2,
            cache_write: 1,
        },
    };
    store.insert_token_events(&[event]).unwrap();
    drop(store);
    let report = token_report(now, Some(&db));
    assert!(report.available);
    assert_eq!(report.events, 1);
    assert_eq!(report.totals.today.requests, 1);
    assert_eq!(report.totals.today.usage.output, 3);
    assert_eq!(report.totals.days7.usage.uncached_in, 5);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn token_flags_parse_json_and_csv() {
    let plain = parse_args(args(&["--cli", "token"])).unwrap().unwrap();
    assert_eq!(plain.command, Command::Token);
    assert_eq!(plain.format, OutputFormat::Json);
    let json = parse_args(args(&["--cli", "token", "--json"]))
        .unwrap()
        .unwrap();
    assert_eq!(json.format, OutputFormat::Json);
    let csv = parse_args(args(&["--cli", "token", "--csv"]))
        .unwrap()
        .unwrap();
    assert_eq!(csv.command, Command::Token);
    assert_eq!(csv.format, OutputFormat::Csv);
    // 未知 flag 仍是用法错误（退出码 2）
    let unknown = parse_args(args(&["--cli", "token", "--xml"])).unwrap_err();
    assert_eq!(unknown, CliError::ExtraArgument("--xml".to_string()));
    assert_eq!(unknown.exit_code(), 2);
}

/// 造一个只含指定事件的最小库，返回 (目录, 库路径)。
fn token_db(tag: &str, now: i64, events: &[(&str, &str, &str, u64)]) -> (PathBuf, PathBuf) {
    let dir = temp_dir(tag);
    let db = dir.join(paths::CLIPBOARD_DB);
    let store = Store::open(&db).unwrap();
    let rows: Vec<yilan_core::token::TokenEvent> = events
        .iter()
        .map(
            |(model, cwd, session, uncached_in)| yilan_core::token::TokenEvent {
                session_id: session.to_string(),
                cwd: cwd.to_string(),
                provider: "deepseek-account".to_string(),
                model: model.to_string(),
                ts_ms: now - 1_000,
                usage: yilan_core::token::TokenUsage {
                    uncached_in: *uncached_in,
                    output: 0,
                    cache_read: 0,
                    cache_write: 0,
                },
            },
        )
        .collect();
    store.insert_token_events(&rows).unwrap();
    drop(store);
    (dir, db)
}

#[test]
fn token_offline_flag_is_token_only_and_defaults_false() {
    let online = parse_args(args(&["--cli", "token"])).unwrap().unwrap();
    assert!(!online.offline);
    let offline = parse_args(args(&["--cli", "token", "--offline", "--json"]))
        .unwrap()
        .unwrap();
    assert!(offline.offline);
    assert_eq!(offline.command, Command::Token);
    assert_eq!(offline.format, OutputFormat::Json);
    assert!(matches!(
        parse_args(args(&["--cli", "status", "--offline"])),
        Err(CliError::ExtraArgument(_))
    ));
}

#[test]
fn token_report_carries_cost_blocks_and_sessions() {
    let now = 1_700_000_000_000i64;
    let (dir, db) = token_db(
        "token-cost",
        now,
        &[
            ("deepseek-flash", "/w/alpha", "s-alpha", 1_000_000),
            ("deepseek-v4.1-flash-eco", "/w/beta", "s-beta", 500_000),
        ],
    );
    let report = token_report_with(now, Some(&db), None);
    let value = serde_json::to_value(&report).unwrap();
    // 定价表口径
    assert_eq!(value["cost"]["currency"], "USD");
    assert_eq!(value["cost"]["captured_at"], "2026-12-16");
    assert_eq!(value["cost"]["pricing_source"], "embedded");
    assert_eq!(
        value["cost"]["pricing_updated_ms"].as_i64(),
        Some(1_797_425_593_016)
    );
    assert!(value["cost"]["snapshot_models"].as_u64().unwrap() >= 5000);
    assert_eq!(value["cost"]["today"]["priced_events"], 1);
    assert_eq!(value["cost"]["today"]["unpriced_events"], 1);
    let total = value["cost"]["today"]["total"].as_f64().unwrap();
    assert!(
        (total - 0.15).abs() < 1e-12,
        "1M × 0.15/M = 0.15，实际 {total}"
    );
    // 未定价模型单列，且不进金额
    let unpriced: Vec<&str> = value["cost"]["unpriced_models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap())
        .collect();
    assert_eq!(unpriced, vec!["deepseek-v4.1-flash-eco"]);
    // 5 小时块
    assert_eq!(value["blocks"]["hours"].as_array().unwrap().len(), 5);
    assert_eq!(value["blocks"]["totals"]["requests"], 2);
    assert!(value["blocks"]["label"].as_str().unwrap().contains(":00"));
    // 会话维度（近 30 天，按用量降序）
    let sessions = value["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0]["session_id"], "s-alpha");
    assert_eq!(sessions[0]["project"], "alpha");
    assert_eq!(sessions[1]["cost"], serde_json::Value::Null);
    assert_eq!(sessions[1]["unpriced_requests"], 1);
    // 逐日：今天一行有成本
    let daily = value["daily"].as_array().unwrap();
    assert_eq!(daily.len(), 30);
    let today = daily.last().unwrap();
    assert_eq!(today["requests"], 2);
    assert!(today["cost"].as_f64().unwrap() > 0.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn token_csv_has_stable_header_and_escapes_fields() {
    let now = 1_700_000_000_000i64;
    let (dir, db) = token_db(
        "token-csv",
        now,
        &[("deepseek-flash", "/w/a,b", "s1", 2_000_000)],
    );
    let report = token_report_with(now, Some(&db), None);
    let csv = token_csv(&report);
    let mut lines = csv.lines();
    assert_eq!(lines.next().unwrap(), TOKEN_CSV_HEADER);
    let row = lines.next().unwrap();
    assert!(row.starts_with("s1,"));
    // 含逗号的 cwd 必须加引号
    assert!(row.contains("\"/w/a,b\""), "含逗号字段未转义：{row}");
    assert!(row.contains(",2000000,"));
    assert_eq!(lines.count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn token_report_override_file_shadows_embedded_price() {
    let now = 1_700_000_000_000i64;
    let (dir, db) = token_db(
        "token-override",
        now,
        &[("deepseek-flash", "/w/a", "s1", 1_000_000)],
    );
    let base = token_report_with(now, Some(&db), None);
    assert!((base.cost.today.total - 0.15).abs() < 1e-12);

    let override_path = dir.join("token-pricing.json");
    std::fs::write(
        &override_path,
        r#"{"models":{"deepseek-flash":{"input":1.0,"output":2.0,"cache_read":0.003}}}"#,
    )
    .unwrap();
    let overridden = token_report_with(now, Some(&db), Some(&override_path));
    assert!(
        (overridden.cost.today.total - 1.0).abs() < 1e-12,
        "覆盖表应把单价改成 1.0/M，实际 {}",
        overridden.cost.today.total
    );
    assert_eq!(overridden.cost.override_error, None);

    std::fs::write(&override_path, "{broken").unwrap();
    let broken = token_report_with(now, Some(&db), Some(&override_path));
    assert!(broken.cost.override_error.is_some());
    // 覆盖表坏掉时回落内嵌表，不把成本算成 0
    assert!((broken.cost.today.total - 0.15).abs() < 1e-12);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ocr_command_takes_path_and_privacy_flag() {
    let invocation = parse_args(args(&["--cli", "ocr", "/tmp/a.png"]))
        .unwrap()
        .unwrap();
    assert_eq!(invocation.command, Command::Ocr);
    assert_eq!(invocation.args, vec!["/tmp/a.png".to_string()]);
    assert_eq!(invocation.format, OutputFormat::Json);

    let privacy = parse_args(args(&["--cli", "ocr", "--privacy", "/tmp/a.png"]))
        .unwrap()
        .unwrap();
    assert_eq!(
        privacy.args,
        vec!["--privacy".to_string(), "/tmp/a.png".to_string()]
    );

    // --csv 对非 token 命令仍按 JSON 输出（既有语义，ocr 不另开分支）。
    let csv = parse_args(args(&["--cli", "ocr", "--csv", "/tmp/b.png"]))
        .unwrap()
        .unwrap();
    assert_eq!(csv.format, OutputFormat::Csv);
    assert_eq!(csv.args, vec!["/tmp/b.png".to_string()]);

    // 其它子命令依旧不接受多余参数。
    let extra = parse_args(args(&["--cli", "status", "x.png"])).unwrap_err();
    assert_eq!(extra, CliError::ExtraArgument("x.png".to_string()));
}

#[test]
fn ocr_argument_parsing_rejects_bad_input() {
    let missing = ocr::parse(&[]).unwrap_err();
    assert_eq!(missing, ocr::OcrArgError::MissingPath);
    assert_eq!(missing.exit_code(), 2);
    assert!(missing.message().contains("--cli ocr"));

    let multiple = ocr::parse(&args(&["a.png", "b.png"])).unwrap_err();
    assert_eq!(
        multiple,
        ocr::OcrArgError::MultiplePaths("b.png".to_string())
    );

    let unknown = ocr::parse(&args(&["--nope", "a.png"])).unwrap_err();
    assert_eq!(unknown, ocr::OcrArgError::UnknownFlag("--nope".to_string()));
}

#[test]
fn ocr_missing_file_exits_one_without_panicking() {
    let code = ocr::execute(&args(&["/tmp/yilan-cli-ocr-definitely-missing.png"]));
    assert_eq!(code, 1);
}

#[test]
fn metrics_range_and_format_flags_parse_with_day_default() {
    let plain = parse_args(args(&["--cli", "metrics"])).unwrap().unwrap();
    assert_eq!(plain.command, Command::Metrics);
    assert_eq!(plain.format, OutputFormat::Json);
    assert_eq!(plain.range, HistoryRange::Day);
    let csv = parse_args(args(&["--cli", "metrics", "--range", "6h", "--csv"]))
        .unwrap()
        .unwrap();
    assert_eq!(csv.format, OutputFormat::Csv);
    assert_eq!(csv.range, HistoryRange::SixHours);
    for (raw, expected) in [
        ("1h", HistoryRange::Hour),
        ("6h", HistoryRange::SixHours),
        ("24h", HistoryRange::Day),
        ("7d", HistoryRange::Week),
    ] {
        let inv = parse_args(args(&["--cli", "metrics", "--range", raw]))
            .unwrap()
            .unwrap();
        assert_eq!(inv.range, expected);
    }
    assert!(COMMANDS.contains(&"metrics"));
    assert!(USAGE.contains("metrics [--range <1h|6h|24h|7d>]"));

    let bad = parse_args(args(&["--cli", "metrics", "--range", "2h"])).unwrap_err();
    assert_eq!(bad, CliError::InvalidRange("2h".to_string()));
    assert_eq!(bad.exit_code(), 2);
    assert!(bad.message().contains("1h / 6h / 24h / 7d"));
    let missing = parse_args(args(&["--cli", "metrics", "--range"])).unwrap_err();
    assert_eq!(missing, CliError::MissingValue("--range".to_string()));
    assert_eq!(missing.exit_code(), 2);
    let extra = parse_args(args(&["--cli", "metrics", "x"])).unwrap_err();
    assert_eq!(extra, CliError::ExtraArgument("x".to_string()));
    let unknown = parse_args(args(&["--cli", "metrics", "--xml"])).unwrap_err();
    assert_eq!(unknown, CliError::ExtraArgument("--xml".to_string()));
}

#[test]
fn metrics_report_exports_history_json_and_csv_shapes() {
    let dir = temp_dir("metrics");
    let db = dir.join(paths::CLIPBOARD_DB);
    let now = 1_800_000_000_000u64;
    {
        let store = Store::open(&db).unwrap();
        let sample = MetricHistorySample {
            ts_ms: now - 30_000,
            cpu: 0.25,
            mem_ratio: 0.5,
            mem_used: 8_000,
            mem_total: 16_000,
            rx_bps: Some(1_000.0),
            tx_bps: None,
            disk_read_bps: Some(2_000.0),
            disk_write_bps: None,
            swap_used: Some(1_024),
            swap_total: Some(2_048),
            pressure_pct: Some(42.0),
            gpu_usage: Some(0.5),
            gpu_power_w: Some(3.5),
            battery_percent: Some(88.0),
            fan_rpm_avg: Some(1_200.0),
            mem_compressed: Some(4_096),
        };
        store.history_insert(&sample).unwrap();
        store
            .history_insert(&MetricHistorySample {
                ts_ms: now - 5_000,
                cpu: 0.75,
                ..sample
            })
            .unwrap();
    }
    let history = metrics_report(now, Some(&db), HistoryRange::Hour);
    assert_eq!(history.range, "1h");
    assert_eq!(history.points.len(), 2);
    assert_eq!(history.points[0].samples, 1);
    let value: serde_json::Value = serde_json::from_str(&to_json(&history).unwrap()).unwrap();
    for key in ["range", "from_ms", "to_ms", "bucket_ms", "points"] {
        assert!(value.get(key).is_some(), "缺字段 {key}");
    }
    let point = &value["points"][0];
    for key in [
        "ts_ms",
        "cpu",
        "mem_ratio",
        "mem_used",
        "mem_total",
        "rx_bps",
        "tx_bps",
        "disk_read_bps",
        "disk_write_bps",
        "samples",
        "swap_used",
        "swap_total",
        "pressure_pct",
        "gpu_usage",
        "gpu_power_w",
        "battery_percent",
        "fan_rpm_avg",
        "mem_compressed",
    ] {
        assert!(point.get(key).is_some(), "缺字段 {key}");
    }
    assert!(point["tx_bps"].is_null());
    assert_eq!(point["swap_used"], 1_024.0);

    let csv = metrics_csv(&history);
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], METRICS_CSV_HEADER);
    assert_eq!(lines.len(), history.points.len() + 1);
    let cells: Vec<&str> = lines[1].split(',').collect();
    assert_eq!(cells.len(), 18);
    assert_eq!(cells[1], "0.25");
    assert_eq!(cells[6], "", "None 的速率留空，不填 0");
    assert_eq!(cells[9], "1");
    assert_eq!(cells[10], "1024");
    assert_eq!(cells[12], "42");
    assert_eq!(cells[17], "4096");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn metrics_report_empty_and_missing_db_yield_empty_points() {
    let dir = temp_dir("metrics-empty");
    let missing = dir.join("absent.db");
    let now = 1_800_000_000_000u64;
    let history = metrics_report(now, Some(&missing), HistoryRange::Day);
    assert!(!missing.exists(), "查询不应创建空库");
    assert!(history.points.is_empty());
    assert_eq!(history.from_ms, now - HistoryRange::Day.span_ms());
    let value: serde_json::Value = serde_json::from_str(&to_json(&history).unwrap()).unwrap();
    assert_eq!(value["points"].as_array().unwrap().len(), 0);
    assert_eq!(metrics_csv(&history), METRICS_CSV_HEADER);

    let db = dir.join(paths::CLIPBOARD_DB);
    drop(Store::open(&db).unwrap());
    let history = metrics_report(now, Some(&db), HistoryRange::Week);
    assert!(history.points.is_empty());
    assert_eq!(history.range, "7d");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn network_flags_parse_minutes_and_modes() {
    let plain = parse_args(args(&["--cli", "network"])).unwrap().unwrap();
    assert_eq!(plain.command, Command::Network);
    assert_eq!(plain.format, OutputFormat::Json);
    assert_eq!(plain.minutes, 60, "默认 60 分钟");
    let csv = parse_args(args(&["--cli", "network", "--minutes", "15", "--csv"]))
        .unwrap()
        .unwrap();
    assert_eq!(csv.minutes, 15);
    assert_eq!(csv.format, OutputFormat::Csv);
    assert_eq!(
        parse_args(args(&["--cli", "network", "--minutes", "1"]))
            .unwrap()
            .unwrap()
            .minutes,
        1
    );
    assert_eq!(
        parse_args(args(&["--cli", "network", "--minutes", "60"]))
            .unwrap()
            .unwrap()
            .minutes,
        60
    );
    for bad in ["0", "61", "abc", "-5"] {
        let err = parse_args(args(&["--cli", "network", "--minutes", bad])).unwrap_err();
        assert_eq!(err, CliError::InvalidMinutes(bad.to_string()));
        assert_eq!(err.exit_code(), 2);
        assert!(err.message().contains("1–60"));
    }
    let missing = parse_args(args(&["--cli", "network", "--minutes"])).unwrap_err();
    assert_eq!(missing, CliError::MissingValue("--minutes".to_string()));
    assert_eq!(missing.exit_code(), 2);
    let extra = parse_args(args(&["--cli", "network", "x"])).unwrap_err();
    assert_eq!(extra, CliError::ExtraArgument("x".to_string()));
    let unknown = parse_args(args(&["--cli", "network", "--pid", "1"])).unwrap_err();
    assert_eq!(unknown, CliError::ExtraArgument("--pid".to_string()));
    let wrong = parse_args(args(&["--cli", "status", "--minutes", "5"])).unwrap_err();
    assert_eq!(wrong, CliError::ExtraArgument("--minutes".to_string()));
    assert!(COMMANDS.contains(&"network"));
    assert!(USAGE.contains("network [--minutes <1-60>]"));
}

#[test]
fn network_report_empty_and_missing_db_yield_empty_tables() {
    let dir = temp_dir("network-empty");
    let missing = dir.join("absent.db");
    let now = 1_800_000_000_000u64;
    let history = network_report(now, Some(&missing), 60);
    assert!(!missing.exists(), "查询不应创建空库");
    assert_eq!(history.minutes, 60);
    assert_eq!(history.from_ms, now - 3_600_000);
    assert_eq!(history.to_ms, now);
    assert_eq!(history.bucket_ms, 12_000);
    assert!(history.processes.is_empty() && history.apps.is_empty() && history.series.is_empty());
    let value: serde_json::Value = serde_json::from_str(&to_json(&history).unwrap()).unwrap();
    for key in [
        "minutes",
        "from_ms",
        "to_ms",
        "bucket_ms",
        "processes",
        "apps",
        "series",
    ] {
        assert!(value.get(key).is_some(), "缺字段 {key}");
    }
    assert_eq!(value["processes"].as_array().unwrap().len(), 0);
    assert_eq!(network_csv(&history), NETWORK_CSV_HEADER, "空表仅表头");
    // 已存在的空库（有表无行）同样返回空数组 / 表头。
    let db = dir.join(paths::CLIPBOARD_DB);
    drop(Store::open(&db).unwrap());
    let history = network_report(now, Some(&db), 15);
    assert_eq!(history.minutes, 15);
    assert!(history.processes.is_empty() && history.apps.is_empty());
    assert_eq!(network_csv(&history), NETWORK_CSV_HEADER);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn network_report_reads_history_json_csv_without_modifying_db() {
    let dir = temp_dir("network-report");
    let db = dir.join(paths::CLIPBOARD_DB);
    let now = 1_800_000_000_000u64;
    {
        let store = Store::open(&db).unwrap();
        store
            .network_history_insert(&[
                NetworkHistorySample {
                    ts_ms: now - 10_000,
                    pid: 10,
                    name: "Electron".to_string(),
                    bundle: None,
                    rx_bytes: 1_000,
                    tx_bytes: 100,
                },
                NetworkHistorySample {
                    ts_ms: now - 10_000,
                    pid: 11,
                    name: "Electron".to_string(),
                    bundle: None,
                    rx_bytes: 500,
                    tx_bytes: 50,
                },
                NetworkHistorySample {
                    ts_ms: now - 5_000,
                    pid: 20,
                    name: "Safari".to_string(),
                    bundle: None,
                    rx_bytes: 2_000,
                    tx_bytes: 200,
                },
            ])
            .unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    let history = network_report(now, Some(&db), 60);
    assert_eq!(history.processes.len(), 3, "同名多 PID 分开");
    assert_eq!(history.apps.len(), 2, "按应用同名合并");
    let electron = history
        .apps
        .iter()
        .find(|row| row.name == "Electron")
        .unwrap();
    assert_eq!(
        (electron.rx_bytes, electron.tx_bytes, electron.process_count),
        (1_500, 150, 2)
    );
    assert!(history.series.is_empty(), "CLI 不选进程，series 为空");
    let value: serde_json::Value = serde_json::from_str(&to_json(&history).unwrap()).unwrap();
    assert_eq!(value["minutes"], 60);
    assert_eq!(value["processes"].as_array().unwrap().len(), 3);
    assert_eq!(value["apps"].as_array().unwrap().len(), 2);
    assert_eq!(value["series"].as_array().unwrap().len(), 0);
    let csv = network_csv(&history);
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], NETWORK_CSV_HEADER);
    assert_eq!(
        lines.len(),
        1 + history.processes.len() + history.apps.len()
    );
    assert_eq!(lines[1].split(',').count(), 8);
    assert!(lines
        .iter()
        .any(|line| line.starts_with("app,,Electron,,1500,150,")));
    let after = std::fs::read(&db).unwrap();
    assert_eq!(before, after, "只读查询不改库（含 schema / WAL 内容）");
}

fn clip_draft(hash: &str, text: &str) -> ClipDraft {
    ClipDraft {
        kind: ClipKind::Text,
        text: Some(text.to_string()),
        preview: text.to_string(),
        image_file: None,
        image_width: None,
        image_height: None,
        content_hash: hash.to_string(),
        source_bundle_id: Some("com.apple.TextEdit".to_string()),
        source_app_name: Some("TextEdit".to_string()),
        truncated: false,
        rtf: None,
        html: None,
        rtf_dropped: false,
    }
}

fn clip_args(raw: &[&str]) -> Vec<String> {
    raw.iter().map(|item| item.to_string()).collect()
}

#[test]
fn clipboard_cli_parses_list_and_search_flags() {
    let list = parse_args(args(&["--cli", "clipboard", "list"]))
        .unwrap()
        .unwrap();
    assert_eq!(list.command, Command::Clipboard);
    let clip = list.clip.unwrap();
    assert_eq!(clip.sub, clipboard::ClipSubcommand::List);
    assert_eq!(clip.query, None);
    assert_eq!(clip.mode, SearchMode::Fuzzy);
    assert_eq!(clip.limit, clipboard::DEFAULT_LIMIT);

    let search = parse_args(args(&[
        "--cli",
        "clipboard",
        "search",
        "--mode",
        "regex",
        "--limit",
        "5",
        "alpha",
        "--json",
    ]))
    .unwrap()
    .unwrap();
    let clip = search.clip.unwrap();
    assert_eq!(clip.sub, clipboard::ClipSubcommand::Search);
    assert_eq!(clip.query.as_deref(), Some("alpha"));
    assert_eq!(clip.mode, SearchMode::Regex);
    assert_eq!(clip.limit, 5);
    assert_eq!(search.format, OutputFormat::Json);
    assert!(COMMANDS.contains(&"clipboard"));
    assert!(USAGE.contains("clipboard search <query>"));
}

#[test]
fn clipboard_cli_rejects_bad_usage_with_exit_2() {
    for raw in [
        vec!["--cli", "clipboard"],
        vec!["--cli", "clipboard", "export"],
        vec!["--cli", "clipboard", "search"],
        vec!["--cli", "clipboard", "search", "a", "b"],
        vec!["--cli", "clipboard", "list", "extra"],
        vec!["--cli", "clipboard", "search", "a", "--mode", "mixed"],
        vec!["--cli", "clipboard", "list", "--mode", "fuzzy"],
        vec!["--cli", "clipboard", "list", "--limit", "0"],
        vec!["--cli", "clipboard", "list", "--limit", "501"],
        vec!["--cli", "clipboard", "list", "--limit", "abc"],
        vec!["--cli", "clipboard", "list", "--csv"],
        vec!["--cli", "clipboard", "list", "--nope"],
        vec!["--cli", "clipboard", "search", "a", "--mode"],
        vec!["--cli", "clipboard", "list", "--limit"],
    ] {
        let err = parse_args(args(&raw)).unwrap_err();
        assert_eq!(err.exit_code(), 2, "{raw:?} 应是用法错误");
    }
}

#[test]
fn clipboard_cli_lists_reads_and_masks_secret_without_writing() {
    let dir = temp_dir("clip");
    let db = dir.join(paths::CLIPBOARD_DB);
    let secret_id;
    {
        let store = Store::open(&db).unwrap();
        let a = store
            .upsert(&clip_draft("h-a", "alpha report"), 100.0)
            .unwrap();
        store
            .upsert(&clip_draft("h-b", "beta note"), 200.0)
            .unwrap();
        let secret = store
            .upsert(&clip_draft("h-s", "hunter2 secret"), 300.0)
            .unwrap();
        secret_id = secret.id.clone();
        store.set_secret(&secret.id, true).unwrap();
        store.set_pinned(&a.id, true, 150.0).unwrap();
    }
    let before = std::fs::read(&db).unwrap();
    let list = clipboard::parse(&clip_args(&["list", "--limit", "10"])).unwrap();
    let items = clipboard::run(Some(&db), &list).unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].preview, "alpha report", "置顶在前");
    assert!(items[0].is_pinned);
    assert_eq!(items[1].id, secret_id);
    assert!(items[1].is_secret);
    assert_eq!(items[1].preview, SECRET_MASK);
    assert_eq!(items[2].preview, "beta note");
    assert_eq!(items[2].kind, "text");
    assert_eq!(items[2].source_app_name.as_deref(), Some("TextEdit"));
    let json = to_json(&items).unwrap();
    assert!(!json.contains("hunter2"), "secret 正文不得出现在 CLI 输出");
    assert!(!json.contains("\"text\":"), "CLI 不输出正文字段");
    assert!(json.contains("\"source_app_name\""));

    let limited = clipboard::parse(&clip_args(&["list", "--limit", "1"])).unwrap();
    assert_eq!(clipboard::run(Some(&db), &limited).unwrap().len(), 1);

    let fuzzy = clipboard::parse(&clip_args(&["search", "alpha"])).unwrap();
    let hits = clipboard::run(Some(&db), &fuzzy).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].preview, "alpha report");

    let exact = clipboard::parse(&clip_args(&["search", "beta note", "--mode", "exact"])).unwrap();
    assert_eq!(
        clipboard::run(Some(&db), &exact).unwrap()[0].preview,
        "beta note"
    );

    let regex = clipboard::parse(&clip_args(&["search", "^hunter", "--mode", "regex"])).unwrap();
    let hits = clipboard::run(Some(&db), &regex).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].preview, SECRET_MASK, "搜索命中 secret 也不下发正文");

    let invalid = clipboard::parse(&clip_args(&["search", "(", "--mode", "regex"])).unwrap();
    assert_eq!(clipboard::execute(Some(&db), &invalid), 2);

    assert_eq!(std::fs::read(&db).unwrap(), before, "CLI 查询不得改库");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clipboard_cli_missing_corrupt_and_no_db_paths() {
    let dir = temp_dir("clip-empty");
    let missing = dir.join("absent.db");
    let list = clipboard::parse(&clip_args(&["list"])).unwrap();
    assert_eq!(clipboard::run(Some(&missing), &list).unwrap(), Vec::new());
    assert!(!missing.exists(), "缺失库不创建文件");
    assert_eq!(clipboard::execute(Some(&missing), &list), 0);

    let corrupt = dir.join("corrupt.db");
    std::fs::write(&corrupt, b"not a sqlite database").unwrap();
    assert!(clipboard::run(Some(&corrupt), &list).is_err());
    assert_eq!(clipboard::execute(Some(&corrupt), &list), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn encrypted_db_requires_passcode_and_unlocked_reports_work() {
    let dir = temp_dir("encrypted");
    let db = dir.join(paths::CLIPBOARD_DB);
    let lock_path = dir.join("clipboard-lock.json");
    let lock = yilan_store::lock::PasscodeStore::with_iterations(&lock_path, 100);
    lock.set("cli-pass-1234").unwrap();
    let key = lock.unlock("cli-pass-1234").unwrap().unwrap();
    let now = 1_700_000_000_000i64;
    let store = Store::open(&db).unwrap();
    let event = yilan_core::token::TokenEvent {
        session_id: "s".to_string(),
        cwd: "/tmp/project".to_string(),
        provider: "dsh".to_string(),
        model: "m".to_string(),
        ts_ms: now - 1_000,
        usage: yilan_core::token::TokenUsage {
            uncached_in: 5,
            output: 3,
            cache_read: 0,
            cache_write: 0,
        },
    };
    store.insert_token_events(&[event]).unwrap();
    let backup = store.rewrap(Some(key.db())).unwrap();
    assert!(backup.is_file());
    drop(store);

    // 缺口令 / 错口令：中文原因，不静默降级为空报告。
    let missing = match open_cli_store_from(Some(&db), Some(&lock_path), "") {
        Err(err) => err,
        Ok(_) => panic!("缺口令应被拒绝"),
    };
    assert!(missing.contains("YILAN_CLIP_PASSCODE"), "{missing}");
    let wrong = match open_cli_store_from(Some(&db), Some(&lock_path), "wrong-pass") {
        Err(err) => err,
        Ok(_) => panic!("错口令应被拒绝"),
    };
    assert!(wrong.contains("口令错误"), "{wrong}");
    // 正口令：可读；store-aware 报告拿到事件；旧明文入口给出错误而不是 panic。
    let opened = open_cli_store_from(Some(&db), Some(&lock_path), "cli-pass-1234")
        .unwrap()
        .unwrap();
    assert_eq!(opened.token_events_since(0).unwrap().len(), 1);
    let billing = billing_report_with_store(now, Some(&db), Some(&opened));
    assert!(billing.available);
    let plaintext_path = token_report(now, Some(&db));
    assert!(plaintext_path.error.is_some());

    let _ = std::fs::remove_dir_all(&dir);
}
