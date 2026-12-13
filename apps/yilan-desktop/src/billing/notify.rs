//! 系统通知投递：四类提醒只在状态跃迁时投递一次（去重由 `yilan_core::billing::alert::evaluate` 决定）。
//!
//! 折叠规则（契约「通知与刷新」）：同实例的多条用尽 / 偏低 / 恢复合并成**一条**，
//! 正文列出窗口名与各自剩余；不同实例、不同类别互不合并。
//! 未授权时只记一条日志，不 panic（面板内提示条由 UI 承担）。

use tauri::{AppHandle, Runtime};
use tauri_plugin_notification::{NotificationExt, PermissionState};
use yilan_core::billing::notice::percent_text;
use yilan_core::billing::{AlertEvent, AlertKind};

/// 一条待投递的通知（标题 / 正文已按冻结文案生成）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// 把本轮事件折叠成通知列表。
///
/// 分组键 = (实例, 类别)：用尽与偏低共用一组（都是「额度低」，共用一把开关）；
/// 恢复、回升各自一组。
pub fn collapse(events: &[AlertEvent]) -> Vec<Notice> {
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
        .map(|(_, bucket)| collapse_group(&bucket))
        .collect()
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
    // 多窗口：标题保留 provider 段与类别后缀，正文列窗口名与各自剩余。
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

/// 投递系统通知；返回实际发出条数（未授权 / 失败返回 0）。
pub fn deliver<R: Runtime>(app: &AppHandle<R>, events: &[AlertEvent]) -> usize {
    if events.is_empty() {
        return 0;
    }
    if !permitted(app) {
        eprintln!("yilan: 系统通知未授权，额度提醒已跳过");
        return 0;
    }
    let mut sent = 0;
    for notice in collapse(events) {
        match app
            .notification()
            .builder()
            .title(notice.title)
            .body(notice.body)
            .show()
        {
            Ok(()) => sent += 1,
            Err(err) => eprintln!("yilan: 通知投递失败 {err}"),
        }
    }
    sent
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

    fn event(instance: &str, resource: &str, kind: AlertKind, percent: f64) -> AlertEvent {
        AlertEvent {
            key: format!("{instance}.{resource}"),
            instance_id: instance.to_string(),
            resource_id: resource.to_string(),
            kind,
            window_title: resource.to_string(),
            title: format!("{instance} · {resource}{}", kind.title_suffix()),
            body: format!("剩余 {}%", percent),
            remaining_percent: percent,
            previous_percent: None,
            resets_at_ms: None,
        }
    }

    #[test]
    fn single_event_passes_through_verbatim() {
        let events = vec![event("Claude", "5 小时", AlertKind::Exhausted, 0.4)];
        let notices = collapse(&events);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "Claude · 5 小时已用尽");
        assert_eq!(notices[0].body, "剩余 0.4%");
    }

    #[test]
    fn same_instance_low_events_fold_into_one() {
        let events = vec![
            event("Claude", "5 小时", AlertKind::Exhausted, 0.4),
            event("Claude", "每周", AlertKind::Threshold(4), 3.2),
        ];
        let notices = collapse(&events);
        assert_eq!(notices.len(), 1, "同实例的用尽与偏低合并成一条");
        assert_eq!(notices[0].title, "Claude · 2 个窗口已用尽");
        // percent_text 不带百分号（契约：正文里 `剩余 0.4%` 的 % 由文案模板给，这里只拼数字）
        assert!(
            notices[0].body.contains("5 小时 剩余 0.4"),
            "{}",
            notices[0].body
        );
        assert!(
            notices[0].body.contains("每周 剩余 3.2"),
            "{}",
            notices[0].body
        );
    }

    #[test]
    fn different_instances_and_categories_stay_separate() {
        let events = vec![
            event("Claude", "5 小时", AlertKind::Exhausted, 0.4),
            event("Codex", "primary", AlertKind::Exhausted, 0.2),
            event("Claude", "5 小时", AlertKind::Recovered, 100.0),
            event("Claude", "每周", AlertKind::BalanceRecovered, 18.6),
        ];
        let notices = collapse(&events);
        assert_eq!(notices.len(), 4);
    }

    #[test]
    fn empty_input_delivers_nothing() {
        assert!(collapse(&[]).is_empty());
    }
}
