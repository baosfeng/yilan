//! M5 额度提醒投递已收敛到 `crate::notify::deliver`（契约 §5），这里只保留旧调用路径。

pub use crate::notify::deliver::deliver;

#[cfg(test)]
pub use crate::notify::deliver::collapse;

#[cfg(test)]
use yilan_core::billing::{AlertEvent, AlertKind};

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
