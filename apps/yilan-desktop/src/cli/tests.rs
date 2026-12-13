//! CLI 单测：参数解析、未知命令报错、JSON 形状、缺失数据的降级。

use super::*;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use yilan_core::network::TrafficBaseline;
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
        ("help", Command::Help),
    ] {
        let invocation = parse_args(args(&["--cli", raw])).unwrap().unwrap();
        assert_eq!(invocation.command, expected);
    }
    let inline = parse_args(args(&["--cli=version"])).unwrap().unwrap();
    assert_eq!(inline.command, Command::Version);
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
