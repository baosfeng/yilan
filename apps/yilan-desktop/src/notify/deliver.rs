//! 通知折叠与投递（契约 §5）。
//!
//! 折叠规则（M5 冻结）：同实例的多条用尽 / 偏低合并成**一条**，正文列出窗口名与各自剩余；
//! 不同实例、不同类别互不合并。节流规则来自 `settings2::notify::NotificationEvent::throttle`：
//! 每个事件一个时间窗，键可细分（额度提醒按实例分键，避免一家挤掉另一家）。
//! 未授权时只记一条日志，不 panic（面板内提示条由 UI 承担）。
//! 投递通道由 core 的纯函数 `delivery_plan` 决定：presentation / sound / haptic 与
//! `notify.inAppVolume` 都在这里真正被消费；预览与真实投递走同一计划。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::{NotificationExt, PermissionState};
use yilan_core::billing::notice::percent_text;
use yilan_core::billing::{AlertEvent, AlertKind};
use yilan_core::settings2::notify::{
    delivery_plan, DeliveryPlan, NotificationEvent, ResolvedEventConfig,
};
use yilan_core::system_alert::AlertHit;

use crate::notify::sounds;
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

/// 合并后的投递参数：事件偏好 + 音量 + 当前音色设置（`builtinSound` / `customSoundId`）。
#[derive(Clone, Debug, PartialEq)]
struct ResolvedDelivery {
    config: ResolvedEventConfig,
    volume: f64,
    builtin_sound: String,
    custom_sound_id: String,
}

fn resolved<R: Runtime>(app: &AppHandle<R>, event: NotificationEvent) -> Option<ResolvedDelivery> {
    let store = app.try_state::<Arc<SettingsStore>>()?;
    let settings = store.current();
    Some(ResolvedDelivery {
        config: settings.notify.resolved(event),
        volume: settings.notify.in_app_volume,
        builtin_sound: settings.notify.builtin_sound,
        custom_sound_id: settings.notify.custom_sound_id,
    })
}

/// 先算出需要哪些系统能力：只有计划里真的要发系统通知时才查询权限（避免仅声音的配置弹授权框）。
fn plan_for<R: Runtime>(app: &AppHandle<R>, config: &ResolvedEventConfig) -> (bool, DeliveryPlan) {
    let wants_system = delivery_plan(config, true).system_notification;
    let authorized = if wants_system { permitted(app) } else { false };
    (authorized, delivery_plan(config, authorized))
}

/// 按同一计划执行系统通知 / 音效 / 触觉；返回是否有任一通道成功。
fn execute_plan<R: Runtime>(
    app: &AppHandle<R>,
    event: NotificationEvent,
    plan: DeliveryPlan,
    delivery: &ResolvedDelivery,
    title: &str,
    body: &str,
) -> bool {
    let mut delivered = false;
    if plan.system_notification {
        delivered |= post(app, title, body);
    }
    if let Some(kind) = plan.sound {
        match sounds::play_event_sound(
            kind,
            &delivery.builtin_sound,
            &delivery.custom_sound_id,
            delivery.volume,
        ) {
            Ok(()) => delivered = true,
            Err(err) => eprintln!("yilan: {} 音效播放失败：{err}", event.as_str()),
        }
    }
    if plan.haptic {
        // AppKit 触觉反馈走主线程，不阻塞当前投递线程。
        match app.run_on_main_thread(|| {
            if !yilan_platform::feedback::haptic_standard() {
                eprintln!("yilan: 触觉反馈不可用");
            }
        }) {
            Ok(()) => delivered = true,
            Err(err) => eprintln!("yilan: {} 触觉反馈派发失败：{err}", event.as_str()),
        }
    }
    delivered
}

/// 预览投递：读取该事件合并后的偏好（不写偏好、不记账，契约 §7），走与真实投递同一计划。
/// 未授权系统通知时：sound / bannerSound 仍播声音；纯 banner 没有任何通道可执行，返回 false。
pub fn deliver_preview<R: Runtime>(app: &AppHandle<R>, event: NotificationEvent) -> bool {
    let Some(current) = resolved(app, event) else {
        eprintln!("yilan: 设置状态未就绪，预览已跳过");
        return false;
    };
    let (authorized, plan) = plan_for(app, &current.config);
    if plan.is_empty() {
        if current.config.enabled && !authorized && current.config.presentation == "banner" {
            eprintln!("yilan: 系统通知未授权，{} 预览无可执行通道", event.as_str());
        }
        return false;
    }
    execute_plan(
        app,
        event,
        plan,
        &current,
        "一览 · 通知预览",
        event.as_str(),
    )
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
    let base = format!(
        "{}:{}",
        NotificationEvent::SystemAlert.as_str(),
        hit.metric.as_str()
    );
    match hit.kind {
        yilan_core::system_alert::AlertKind::Triggered => base,
        // 恢复通知不占触发的 60s 节流窗口，避免刚触发就恢复时被吞。
        yilan_core::system_alert::AlertKind::Recovered => format!("{base}:recover"),
    }
}

/// 事件内细分键 → 全局节流键：带事件前缀，不同事件 / 不同动作点各自记账。
pub fn event_throttle_key(event: NotificationEvent, part: &str) -> String {
    format!("{}:{part}", event.as_str())
}

/// 通用事件投递入口（截图完成 / 剪贴板动作 / 面板展开收起等事件源共用）。
///
/// 复用 [`deliver_keyed`] 的偏好合并、三通道计划与节流；`throttle_key` 只写事件内细分键
/// （如 `done` / `paste` / `show` / `hide`），对外自动加事件前缀。
/// 预览不经过这里（`deliver_preview` 不记账、不写偏好）。
pub fn deliver_event<R: Runtime>(
    app: &AppHandle<R>,
    event: NotificationEvent,
    throttle_key: &str,
    title: &str,
    body: &str,
) -> bool {
    deliver_keyed(
        app,
        event,
        &event_throttle_key(event, throttle_key),
        title,
        body,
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
    let Some(current) = resolved(app, event) else {
        eprintln!("yilan: 设置状态未就绪，通知已跳过");
        return false;
    };
    if !current.config.enabled {
        return false;
    }
    let (authorized, plan) = plan_for(app, &current.config);
    if plan.is_empty() {
        // banner / bannerSound 在未授权时仍可能走声音或触觉；走到这里说明三通道都空。
        if !authorized && matches!(current.config.presentation, "banner" | "bannerSound") {
            eprintln!("yilan: 系统通知未授权，{} 已跳过", event.as_str());
        }
        return false;
    }
    if let Some(notifier) = app.try_state::<Arc<Notifier>>() {
        if !notifier.allow(event, key, now_ms()) {
            return false;
        }
    }
    execute_plan(app, event, plan, &current, title, body)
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
            kind: yilan_core::system_alert::AlertKind::Triggered,
        };
        let disk = AlertHit {
            metric: yilan_core::system_alert::AlertMetric::DiskFree,
            value: 4.0,
            threshold: 10.0,
            sustain_ms: 10_000,
            kind: yilan_core::system_alert::AlertKind::Triggered,
        };
        assert_eq!(alert_key(&cpu), "systemAlert:cpu");
        assert_eq!(alert_key(&disk), "systemAlert:diskFree");
        assert_ne!(alert_key(&cpu), alert_key(&disk), "不同指标各记各的账");
        let recovered = AlertHit {
            kind: yilan_core::system_alert::AlertKind::Recovered,
            ..cpu.clone()
        };
        assert_eq!(
            alert_key(&recovered),
            "systemAlert:cpu:recover",
            "恢复通知不占触发的节流窗口"
        );
    }

    #[test]
    fn new_event_sources_are_off_by_default() {
        let settings = yilan_core::settings2::notify::NotifySettings::default();
        for event in [
            NotificationEvent::SnipCaptured,
            NotificationEvent::ClipboardAction,
            NotificationEvent::PanelToggle,
        ] {
            let config = settings.resolved(event);
            assert!(!config.enabled, "{} 默认关", event.as_str());
            assert!(
                delivery_plan(&config, true).is_empty(),
                "{} 默认不产生任何通道（即使已授权）",
                event.as_str()
            );
        }
    }

    #[test]
    fn enabled_event_source_consumes_all_four_columns() {
        let mut settings = yilan_core::settings2::notify::NotifySettings::default();
        for event in [
            NotificationEvent::SnipCaptured,
            NotificationEvent::ClipboardAction,
            NotificationEvent::PanelToggle,
        ] {
            let mut config = event.default_config();
            config.enabled = Some(true);
            config.sound = Some("custom".into());
            config.presentation = Some("bannerSound".into());
            config.haptic = Some("standard".into());
            settings.events.insert(event.as_str().to_string(), config);
        }
        for event in [
            NotificationEvent::SnipCaptured,
            NotificationEvent::ClipboardAction,
            NotificationEvent::PanelToggle,
        ] {
            let config = settings.resolved(event);
            let plan = delivery_plan(&config, true);
            assert!(config.enabled);
            assert!(!plan.system_notification, "不支持系统通知的事件不发横幅");
            assert_eq!(
                plan.sound,
                Some(yilan_core::settings2::notify::SoundKind::Custom)
            );
            assert!(plan.haptic, "haptic=standard 必须进计划");
            assert!(!plan.is_empty());
        }
    }

    #[test]
    fn event_source_throttle_keys_are_scoped_and_independent() {
        assert_eq!(
            event_throttle_key(NotificationEvent::PanelToggle, "show"),
            "panelToggle:show"
        );
        assert_ne!(
            event_throttle_key(NotificationEvent::PanelToggle, "show"),
            event_throttle_key(NotificationEvent::PanelToggle, "hide")
        );
        assert_ne!(
            event_throttle_key(NotificationEvent::SnipCaptured, "done"),
            event_throttle_key(NotificationEvent::ClipboardAction, "done")
        );

        let notifier = Notifier::new();
        let now = 1_000_000;
        let show = event_throttle_key(NotificationEvent::PanelToggle, "show");
        let hide = event_throttle_key(NotificationEvent::PanelToggle, "hide");
        let snip = event_throttle_key(NotificationEvent::SnipCaptured, "done");
        for _ in 0..120 {
            assert!(notifier.allow(NotificationEvent::PanelToggle, &show, now));
        }
        assert!(!notifier.allow(NotificationEvent::PanelToggle, &show, now));
        assert!(
            notifier.allow(NotificationEvent::PanelToggle, &hide, now),
            "同一事件 show / hide 各记各的账"
        );
        assert!(
            notifier.allow(NotificationEvent::SnipCaptured, &snip, now),
            "面板事件用满额度不挤占截图事件"
        );
    }
}
