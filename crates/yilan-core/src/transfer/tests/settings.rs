//! 设置单测：默认全关、归一化、老键名、绝对路径校验、放行组合。

use super::*;
use crate::transfer::policy::AcceptReason;

const T0: i64 = 1_760_000_000_000;

#[test]
fn defaults_require_pin() {
    let settings = TransferSettings::default();
    assert!(!settings.auto_accept.enabled);
    assert_eq!(settings.auto_accept.minutes, 10);
    assert_eq!(settings.size_threshold_mb, 0);
    assert_eq!(settings.history_limit, 200);
    assert!(settings.receive_dir.is_none());
    let verdict = settings.acceptance(false, 1, T0);
    assert!(!verdict.accepted);
    assert_eq!(verdict.reason, AcceptReason::RequiresPin);
}

#[test]
fn normalize_clamps_every_field() {
    let mut settings = TransferSettings {
        receive_dir: Some("  ".to_string()),
        auto_accept: AutoAccept {
            enabled: false,
            minutes: 7,
            window_start: T0,
        },
        size_threshold_mb: 99_999,
        history_limit: 0,
    };
    settings.normalize();
    assert_eq!(settings.auto_accept.minutes, 10);
    assert_eq!(settings.auto_accept.window_start, 0);
    assert_eq!(settings.size_threshold_mb, MAX_SIZE_THRESHOLD_MB);
    assert_eq!(settings.history_limit, 1);
    assert!(settings.receive_dir.is_none());
    settings.history_limit = 5_000;
    settings.normalize();
    assert_eq!(settings.history_limit, 200);
}

#[test]
fn window_and_threshold_drive_acceptance() {
    let mut settings = TransferSettings {
        receive_dir: None,
        auto_accept: AutoAccept {
            enabled: true,
            minutes: 5,
            window_start: 0,
        },
        size_threshold_mb: 10,
        history_limit: 200,
    };
    settings.restart_window(T0);
    assert!(settings.window_open(T0 + 4 * 60_000));
    assert_eq!(settings.window_remaining_secs(T0), 300);
    assert_eq!(
        settings.acceptance(false, 9 * 1024 * 1024, T0).reason,
        AcceptReason::AutoWindow
    );
    assert_eq!(
        settings.acceptance(true, 9 * 1024 * 1024, T0).reason,
        AcceptReason::Paired
    );
    assert!(settings.within_threshold(10 * 1024 * 1024));
    assert!(!settings.within_threshold(11 * 1024 * 1024));
}

#[test]
fn receive_dir_must_be_absolute() {
    // 绝对路径按各平台构造（Windows 的 /Users/... 不算绝对路径）；保留中文目录名验证 Unicode。
    let absolute = std::env::temp_dir()
        .join("局域网互传")
        .to_string_lossy()
        .into_owned();
    assert_eq!(validate_receive_dir(&absolute), Ok(absolute.as_str()));
    assert!(validate_receive_dir("Downloads/局域网互传").is_err());
    assert!(validate_receive_dir("").is_err());
    assert_eq!(
        validate_receive_dir("rel").unwrap_err(),
        SettingsError::ReceiveDirNotAbsolute("rel".to_string())
    );
}

#[test]
fn serde_uses_legacy_keys_from_old_settings() {
    let settings = TransferSettings {
        receive_dir: Some("/tmp/收件".to_string()),
        ..TransferSettings::default()
    };
    let json = serde_json::to_string(&settings).unwrap();
    for key in [
        "receiveDirectoryPath",
        "autoAccept",
        "sizeThresholdMB",
        "historyLimit",
    ] {
        assert!(json.contains(key), "缺 {key}: {json}");
    }
    assert!(json.contains("\"minutes\":10"));
    let partial: TransferSettings = serde_json::from_str("{\"sizeThresholdMB\":12}").unwrap();
    assert_eq!(partial.size_threshold_mb, 12);
    assert_eq!(partial.history_limit, 200);
    assert!(!partial.auto_accept.enabled);
}
