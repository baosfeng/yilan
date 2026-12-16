//! 额度领域层：统一模型、提醒状态机、实例/凭据键、刷新节流。
//!
//! 全部是纯逻辑（唯一的外部依赖是 `time` 的日期换算），不碰网络、SQLite 与 UI。
//! 9 家 provider 的解码与 HTTP 装配在 `yilan-billing`；Tauri 命令在 `yilan-desktop`。

pub mod alert;
pub mod instance;
pub mod model;
pub mod notice;
pub mod pace;
pub mod refresh;

pub use alert::{
    cooldown_elapsed, evaluate, evaluate_balance, is_exhausted, is_reset, reached_threshold,
    recovered_percent, was_exhausted_in_previous_cycle, AlertDecision, AlertEvent, AlertKind,
    AlertObservation, AlertOptions, AlertState, BalanceObservation, BatchDecision,
    DEFAULT_RECOVERY_COOLDOWN_SECS, DEFAULT_RECOVERY_MIN_PERCENT, EXHAUSTED_PERCENT, THRESHOLDS,
};
pub use instance::{
    env_keys, env_kind_token, instance_id, is_default_instance, resolve_env_credential,
    split_instance_id, validate_slug, SlugError, SLUG_MAX_LEN, SLUG_SEPARATOR,
};
pub use model::{
    clamp_fraction, level_of, remaining_from_amounts, remaining_from_used_percent, Balance,
    IncludedBalance, Level, PercentLimit, Period, QuotaWindow, WindowKind,
};
pub use notice::{
    body_recovered, body_recovery, body_remaining, clock_text, event_title, percent_text,
    SUFFIX_EXHAUSTED, SUFFIX_LOW, SUFFIX_RECOVERED, SUFFIX_RECOVERY,
};
pub use pace::{pace_at, pace_of, Pace, PaceState, PACE_TOLERANCE};
pub use refresh::{
    effective_interval_secs, is_due, retry_after_secs, suggested_interval_secs, GlobalBackoff,
    ScreenActivity, DEFAULT_RETRY_AFTER_SECS, MIN_INTERVAL_SECS, SELF_CHECK_SECS,
};
