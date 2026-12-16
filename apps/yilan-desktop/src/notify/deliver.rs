//! 通知折叠与投递（契约 §5）。
//!
//! 折叠规则（M5 冻结）：同实例的多条用尽 / 偏低合并成**一条**，正文列出窗口名与各自剩余；
//! 不同实例、不同类别互不合并。节流规则来自 `settings2::notify::NotificationEvent::throttle`：
//! 每个事件一个时间窗，键可细分（额度提醒按实例分键，避免一家挤掉另一家）。
//! 未授权时只记一条日志，不 panic（面板内提示条由 UI 承担）。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::{NotificationExt, PermissionState};
use yilan_core::billing::notice::percent_text;
use yilan_core::billing::{AlertEvent, AlertKind};
use yilan_core::settings2::notify::NotificationEvent;
use yilan_core::system_alert::AlertHit;

use crate::settings::SettingsStore;

/// 一条待投递的通知（标题 / 正文已按冻结文案生成）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// 每个节流键的投递记录。
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    last_ms: i64,
    hour_start_ms: i64,
    count: u32,
}

/// 节流状态（进程内单例，由 `lib.rs` 注册为 managed state）。
#[derive(Default)]
pub struct Notifier {
    slots: Mutex<HashMap<String, Slot>>,
}

impl Notifier {
    pub fn new() -> Self {
        Self::default()
    }

    /// 是否允许投递；允许时记账。`now_ms` 由调用方给，便于单测。
    pub fn allow(&self, event: NotificationEvent, key: &str, now_ms: i64) -> bool {
        let throttle = event.throttle();
        let mut slots = self.slots.lock().unwrap_or_else(|err| err.into_inner());
        let slot = slots.entry(key.to_string()).or_default();
        if now_ms.saturating_sub(slot.hour_start_ms) >= 3_600_000 {
            slot.hour_start_ms = now_ms;
            slot.count = 0;
        }
        let last = (slot.last_ms > 0).then_some(slot.last_ms);
        if !throttle.allows(last, now_ms, slot.count) {
            return false;
        }
        slot.last_ms = now_ms;
        slot.count += 1;
        true
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 把本轮事件折叠成通知列表（M5 口径，供单测比对文案）。
#[cfg(test)]
pub fn collapse(events: &[AlertEvent]) -> Vec<Notice> {
    collapse_tagged(events)
        .into_iter()
        .map(|(_, _, notice)| notice)
        .collect()
}

/// 带事件类别与分组键的折叠结果：投递层按 `event` 查偏好、按 `key` 记节流。
pub fn collapse_tagged(events: &[AlertEvent]) -> Vec<(NotificationEvent, String, Notice)> {
    let mut groups: Vec<(String, Vec<&AlertEvent>)> = Vec::new();
    for event in events {
        let key = format!("{}\u{1f}{}", event.instance_id, group_of(event.kind));
        match groups.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, bucket)) => bucket.push(event),
            None => groups.push((key, vec![event])),
        }
    }
    groups
        .into_iter()
        .map(|(key, bucket)| {
            let event = bucket
                .first()
                .map(|item| event_of(item.kind))
                .unwrap_or(NotificationEvent::BillingAlert);
            (event, key, collapse_group(&bucket))
        })
        .collect()
}

fn event_of(kind: AlertKind) -> NotificationEvent {
    match kind {
        AlertKind::Exhausted | AlertKind::Threshold(_) => NotificationEvent::BillingAlert,
        AlertKind::Recovered => NotificationEvent::BillingWindowReset,
        AlertKind::BalanceRecovered => NotificationEvent::BillingRecovery,
    }
}

fn group_of(kind: AlertKind) -> String {
    match kind {
        AlertKind::Exhausted | AlertKind::Threshold(_) => "low".to_string(),
        AlertKind::Recovered => "recovered".to_string(),
        AlertKind::BalanceRecovered => "recovery".to_string(),
    }
}

fn collapse_group(bucket: &[&AlertEvent]) -> Notice {
    let Some(first) = bucket.first() else {
        return Notice {
            title: String::new(),
            body: String::new(),
        };
    };
    if bucket.len() == 1 {
        return Notice {
            title: first.title.clone(),
            body: first.body.clone(),
        };
    }
    let provider = first
        .title
        .split(" · ")
        .next()
        .unwrap_or(&first.title)
        .to_string();
    let suffix = first.kind.title_suffix();
    let title = format!("{provider} · {} 个窗口{suffix}", bucket.len());
    let parts: Vec<String> = bucket
        .iter()
        .map(|event| {
            format!(
                "{} 剩余 {}",
                event.window_title,
                percent_text(event.remaining_percent)
            )
        })
        .collect();
    Notice {
        title,
        body: parts.join("，"),
    }
}

fn resolved<R: Runtime>(
    app: &AppHandle<R>,
    event: NotificationEvent,
) -> Option<(bool, &'static str)> {
    let store = app.try_state::<Arc<SettingsStore>>()?;
    let config = store.current().notify.resolved(event);
    Some((config.enabled, config.presentation))
}

/// 预览投递：不读偏好、不记账（契约 §7 `notify_preview` 不写偏好）。
pub fn deliver_preview<R: Runtime>(app: &AppHandle<R>, event: NotificationEvent) -> bool {
    if !permitted(app) {
        eprintln!("yilan: 系统通知未授权，预览已跳过");
        return false;
    }
    post(app, "一览 · 通知预览", event.as_str())
}

/// 系统指标阈值告警投递（M13.5）：与额度提醒共用同一条通道（偏好合并 + 节流 + 未授权日志）。
///
/// 节流键按指标细分，避免 CPU 告警把磁盘告警挤掉；真正的「5 分钟内只提醒一次」
/// 由 core 的 `system_alert` 冷却期执行，这一层的 60s / 20 次每小时只兜底洪水。
pub fn deliver_alert<R: Runtime>(app: &AppHandle<R>, hit: &AlertHit) -> bool {
    let title = format!("一览 · {}", hit.title());
    deliver_keyed(
        app,
        NotificationEvent::SystemAlert,
        &alert_key(hit),
        &title,
        &hit.body(),
    )
}

fn alert_key(hit: &AlertHit) -> String {
    format!(
        "{}:{}",
        NotificationEvent::SystemAlert.as_str(),
        hit.metric.as_str()
    )
}

/// 额度提醒投递：折叠 → 按类别与实例分键节流 → 逐条系统通知。
pub fn deliver<R: Runtime>(app: &AppHandle<R>, events: &[AlertEvent]) -> usize {
    if events.is_empty() {
        return 0;
    }
    let mut sent = 0;
    for (event, key, notice) in collapse_tagged(events) {
        let throttle_key = format!("{}:{key}", event.as_str());
        if deliver_keyed(app, event, &throttle_key, &notice.title, &notice.body) {
            sent += 1;
        }
    }
    sent
}

fn deliver_keyed<R: Runtime>(
    app: &AppHandle<R>,
    event: NotificationEvent,
    key: &str,
    title: &str,
    body: &str,
) -> bool {
    let Some((enabled, presentation)) = resolved(app, event) else {
        eprintln!("yilan: 设置状态未就绪，通知已跳过");
        return false;
    };
    if !enabled || presentation == "none" {
        return false;
    }
    if let Some(notifier) = app.try_state::<Arc<Notifier>>() {
        if !notifier.allow(event, key, now_ms()) {
            return false;
        }
    }
    if !permitted(app) {
        eprintln!("yilan: 系统通知未授权，{} 已跳过", event.as_str());
        return false;
    }
    post(app, title, body)
}

fn post<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) -> bool {
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => true,
        Err(err) => {
            eprintln!("yilan: 通知投递失败 {err}");
            false
        }
    }
}

fn permitted<R: Runtime>(app: &AppHandle<R>) -> bool {
    match app.notification().permission_state() {
        Ok(PermissionState::Granted) => true,
        // 桌面端首次调用时由系统弹一次授权框；拿不到就当未授权。
        Ok(PermissionState::Prompt) => app
            .notification()
            .request_permission()
            .map(|state| matches!(state, PermissionState::Granted))
            .unwrap_or(false),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_blocks_within_min_interval() {
        let notifier = Notifier::new();
        assert!(notifier.allow(NotificationEvent::BillingAlert, "a", 1_000_000));
        assert!(
            !notifier.allow(NotificationEvent::BillingAlert, "a", 1_030_000),
            "60s 内同一键只发一条"
        );
        assert!(notifier.allow(NotificationEvent::BillingAlert, "a", 1_061_000));
    }

    #[test]
    fn throttle_keys_are_independent() {
        let notifier = Notifier::new();
        assert!(notifier.allow(NotificationEvent::BillingAlert, "a", 1_000_000));
        assert!(
            notifier.allow(NotificationEvent::BillingAlert, "b", 1_000_000),
            "不同实例各算一条"
        );
    }

    #[test]
    fn throttle_hour_budget_resets_next_window() {
        let notifier = Notifier::new();
        let start = 10_000_000;
        for index in 0..120 {
            assert!(
                notifier.allow(NotificationEvent::PanelToggle, "k", start + index),
                "第 {} 条应放行",
                index + 1
            );
        }
        assert!(
            !notifier.allow(NotificationEvent::PanelToggle, "k", start + 200),
            "每小时上限 120"
        );
        assert!(
            notifier.allow(NotificationEvent::PanelToggle, "k", start + 3_600_001),
            "下一个小时窗口重新计数"
        );
    }

    #[test]
    fn system_alert_throttle_key_is_per_metric() {
        let cpu = AlertHit {
            metric: yilan_core::system_alert::AlertMetric::Cpu,
            value: 95.0,
            threshold: 90.0,
            sustain_ms: 10_000,
        };
        let disk = AlertHit {
            metric: yilan_core::system_alert::AlertMetric::DiskFree,
            value: 4.0,
            threshold: 10.0,
            sustain_ms: 10_000,
        };
        assert_eq!(alert_key(&cpu), "systemAlert:cpu");
        assert_eq!(alert_key(&disk), "systemAlert:diskFree");
        assert_ne!(alert_key(&cpu), alert_key(&disk), "不同指标各记各的账");
    }
}
