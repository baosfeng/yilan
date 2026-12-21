//! 通知事件表与偏好合并（契约 §5）。
//!
//! 8 类事件是唯一真源：默认开关 / 声音 / 方式 / 触觉都从这里出，
//! 界面与投递层不得另写一份清单。事件缺键逐个回落事件默认（合并语义）。
//! 第 8 类 `systemAlert` 由 M13.5 引入（系统指标阈值告警），阈值在
//! [`SystemAlertRules`]（`notify.systemAlertRules.*`）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{clamp_f64, one_of, Normalize};

mod delivery;
mod system_alert;

pub use delivery::{delivery_plan, DeliveryPlan, SoundKind};
pub use system_alert::{AlertThreshold, SystemAlertRules};

pub const SOUNDS: [&str; 2] = ["builtin", "custom"];
pub const PRESENTATIONS: [&str; 4] = ["banner", "bannerSound", "sound", "none"];
pub const HAPTICS: [&str; 2] = ["off", "standard"];

/// 通知事件 rawValue；键名沿用老仓字面量（含别扭的 `billingWindowReset`，契约 §3 规则 4）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotificationEvent {
    BillingAlert,
    BillingWindowReset,
    BillingRecovery,
    SnipCaptured,
    ClipboardAction,
    TransferFinished,
    PanelToggle,
    SystemAlert,
}

/// 老仓事件 rawValue 原样保留（改名必须附迁移）。
pub const EVENT_IDS: [&str; 8] = [
    "billingAlert",
    "billingWindowReset",
    "billingRecovery",
    "snipCaptured",
    "clipboardAction",
    "transferFinished",
    "panelToggle",
    "systemAlert",
];

impl NotificationEvent {
    pub const ALL: [NotificationEvent; 8] = [
        NotificationEvent::BillingAlert,
        NotificationEvent::BillingWindowReset,
        NotificationEvent::BillingRecovery,
        NotificationEvent::SnipCaptured,
        NotificationEvent::ClipboardAction,
        NotificationEvent::TransferFinished,
        NotificationEvent::PanelToggle,
        NotificationEvent::SystemAlert,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NotificationEvent::BillingAlert => "billingAlert",
            NotificationEvent::BillingWindowReset => "billingWindowReset",
            NotificationEvent::BillingRecovery => "billingRecovery",
            NotificationEvent::SnipCaptured => "snipCaptured",
            NotificationEvent::ClipboardAction => "clipboardAction",
            NotificationEvent::TransferFinished => "transferFinished",
            NotificationEvent::PanelToggle => "panelToggle",
            NotificationEvent::SystemAlert => "systemAlert",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|event| event.as_str() == id)
    }

    /// 是否支持系统通知投递；契约 §5 的 4 类 + M13.5 的系统告警（共 5 类）。
    pub fn posts_system_notification(self) -> bool {
        matches!(
            self,
            NotificationEvent::BillingAlert
                | NotificationEvent::BillingWindowReset
                | NotificationEvent::BillingRecovery
                | NotificationEvent::TransferFinished
                | NotificationEvent::SystemAlert
        )
    }

    /// 事件默认配置（契约 §5 事件表逐行）。
    pub fn default_config(self) -> EventConfig {
        let haptic = match self {
            NotificationEvent::SnipCaptured | NotificationEvent::ClipboardAction => "standard",
            _ => "off",
        };
        let enabled = matches!(
            self,
            NotificationEvent::BillingAlert
                | NotificationEvent::BillingWindowReset
                | NotificationEvent::BillingRecovery
        );
        EventConfig {
            enabled: Some(enabled),
            sound: Some("builtin".into()),
            presentation: Some("bannerSound".into()),
            haptic: Some(haptic.into()),
        }
    }

    /// 节流规则：同一事件在该窗口内最多投递一次 / 每小时上限。
    pub fn throttle(self) -> Throttle {
        match self {
            // M5 已有折叠投递，这里只兜底防抖。
            NotificationEvent::BillingAlert => Throttle::new(60_000, 20, true),
            NotificationEvent::BillingWindowReset => Throttle::new(0, 12, true),
            // 与 `billing::alert::DEFAULT_RECOVERY_COOLDOWN_SECS`（1 小时）一致。
            NotificationEvent::BillingRecovery => Throttle::new(3_600_000, 4, true),
            NotificationEvent::SnipCaptured => Throttle::new(0, 60, false),
            NotificationEvent::ClipboardAction => Throttle::new(0, 60, false),
            NotificationEvent::TransferFinished => Throttle::new(0, 30, true),
            NotificationEvent::PanelToggle => Throttle::new(0, 120, false),
            // 与引擎侧冷却（默认 300s）是两层，互不替代：这层只兜底洪水
            // （同一指标 60s 内不重复、每小时最多 20 条），冷却由 system_alert 执行。
            NotificationEvent::SystemAlert => Throttle::new(60_000, 20, true),
        }
    }
}

/// 节流规则（纯值；投递层按此执行）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Throttle {
    /// 两条通知的最小间隔；0 = 不限制间隔，只受 `max_per_hour` 约束。
    pub min_interval: u64,
    pub max_per_hour: u32,
    /// 同一内容是否折叠为一条。
    pub dedupe: bool,
}

impl Throttle {
    pub const fn new(min_interval: u64, max_per_hour: u32, dedupe: bool) -> Self {
        Self {
            min_interval,
            max_per_hour,
            dedupe,
        }
    }

    /// 是否允许投递：`now - last_ms >= min_interval` 且本小时计数未超上限。
    pub fn allows(&self, last_ms: Option<i64>, now_ms: i64, sent_this_hour: u32) -> bool {
        if sent_this_hour >= self.max_per_hour {
            return false;
        }
        match last_ms {
            Some(last) => now_ms.saturating_sub(last) >= self.min_interval as i64,
            None => true,
        }
    }
}

/// 单个事件的偏好；字段缺失时由 [`NotificationEvent::default_config`] 逐键回落。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct EventConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presentation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub haptic: Option<String>,
}

impl EventConfig {
    /// 校验已填写的字段；`None` 保持缺失，让合并层回默认。
    pub fn normalize(&mut self, event: NotificationEvent) {
        let defaults = event.default_config();
        if let Some(sound) = &mut self.sound {
            one_of(
                sound,
                &SOUNDS,
                defaults.sound.as_deref().unwrap_or("builtin"),
            );
        }
        if let Some(presentation) = &mut self.presentation {
            one_of(
                presentation,
                &PRESENTATIONS,
                defaults.presentation.as_deref().unwrap_or("bannerSound"),
            );
        }
        if let Some(haptic) = &mut self.haptic {
            one_of(
                haptic,
                &HAPTICS,
                defaults.haptic.as_deref().unwrap_or("off"),
            );
        }
        // 不支持系统通知的事件不允许出现只能由系统通知承载的方式，置为应用内。
        if !event.posts_system_notification() {
            if let Some(presentation) = &mut self.presentation {
                if *presentation == "banner" {
                    *presentation = "bannerSound".into();
                }
            }
        }
    }
}

/// 合并后的完整事件配置（消费方不用再处理 `Option`）。
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedEventConfig {
    pub enabled: bool,
    pub sound: &'static str,
    pub presentation: &'static str,
    pub haptic: &'static str,
    pub system_notification: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NotifySettings {
    pub in_app_volume: f64,
    /// `notify.builtinSound`：系统音 id，白名单 [`crate::sound::SYSTEM_SOUND_IDS`]，默认 `tink`。
    pub builtin_sound: String,
    /// `notify.customSoundId`：音效库自定义文件名；空 = 自动取库内第一个。
    pub custom_sound_id: String,
    /// 事件 rawValue -> 配置；`flatten` 让 JSON 路径就是 `notify.<event>.<field>`。
    #[serde(flatten)]
    pub events: BTreeMap<String, EventConfig>,
    /// `notify.systemAlertRules.*`：阈值 / 持续时长 / 冷却期（M13.5）。
    pub system_alert_rules: SystemAlertRules,
}

impl Default for NotifySettings {
    fn default() -> Self {
        let mut events = BTreeMap::new();
        for event in NotificationEvent::ALL {
            events.insert(event.as_str().to_string(), event.default_config());
        }
        Self {
            in_app_volume: 1.0,
            builtin_sound: "tink".to_string(),
            custom_sound_id: String::new(),
            events,
            system_alert_rules: SystemAlertRules::default(),
        }
    }
}

fn presentation_or(value: &str, fallback: Option<&str>) -> &'static str {
    match value {
        "banner" => "banner",
        "bannerSound" => "bannerSound",
        "sound" => "sound",
        "none" => "none",
        _ => match fallback {
            Some("banner") => "banner",
            Some("sound") => "sound",
            Some("none") => "none",
            _ => "bannerSound",
        },
    }
}

fn sound_or(fallback: Option<&str>) -> &'static str {
    match fallback {
        Some("custom") => "custom",
        _ => "builtin",
    }
}

fn haptic_or(fallback: Option<&str>) -> &'static str {
    match fallback {
        Some("standard") => "standard",
        _ => "off",
    }
}

impl NotifySettings {
    /// 事件偏好合并：缺失事件 / 缺失字段逐个回落事件默认。
    pub fn resolved(&self, event: NotificationEvent) -> ResolvedEventConfig {
        let raw = self.events.get(event.as_str());
        let defaults = event.default_config();
        ResolvedEventConfig {
            enabled: raw
                .and_then(|config| config.enabled)
                .or(defaults.enabled)
                .unwrap_or(false),
            sound: match raw.and_then(|config| config.sound.as_deref()) {
                Some("custom") => "custom",
                Some("builtin") => "builtin",
                _ => sound_or(defaults.sound.as_deref()),
            },
            presentation: presentation_or(
                raw.and_then(|config| config.presentation.as_deref())
                    .unwrap_or(""),
                defaults.presentation.as_deref(),
            ),
            haptic: match raw.and_then(|config| config.haptic.as_deref()) {
                Some("standard") => "standard",
                Some("off") => "off",
                _ => haptic_or(defaults.haptic.as_deref()),
            },
            system_notification: event.posts_system_notification(),
        }
    }

    /// 恢复默认（契约第 63 行）：只重置偏好，不动自定义音效文件。
    pub fn reset_to_defaults(&mut self) {
        *self = NotifySettings::default();
    }
}

impl Normalize for NotifySettings {
    fn normalize(&mut self) {
        self.in_app_volume = clamp_f64(self.in_app_volume, 0.0, 1.0, 1.0);
        one_of(
            &mut self.builtin_sound,
            &crate::sound::SYSTEM_SOUND_IDS,
            "tink",
        );
        if !self.custom_sound_id.is_empty()
            && crate::sound::validate_sound_id(&self.custom_sound_id).is_err()
        {
            self.custom_sound_id.clear();
        }
        self.system_alert_rules.normalize();
        // 事件表是唯一真源：已知事件即使文件里缺，也补回默认条目。
        for event in NotificationEvent::ALL {
            let entry = self
                .events
                .entry(event.as_str().to_string())
                .or_insert_with(|| event.default_config());
            entry.normalize(event);
        }
        // 未知事件保留（前向兼容），但只做字段级校验。
        for (id, config) in &mut self.events {
            if NotificationEvent::parse(id).is_none() {
                if let Some(sound) = &mut config.sound {
                    one_of(sound, &SOUNDS, "builtin");
                }
                if let Some(presentation) = &mut config.presentation {
                    one_of(presentation, &PRESENTATIONS, "bannerSound");
                }
                if let Some(haptic) = &mut config.haptic {
                    one_of(haptic, &HAPTICS, "off");
                }
            }
        }
    }
}

/// M8 明确不新增的事件候选（契约 §5「M8 不新增事件类型」）。
/// 表先落在这里，默认关 + 节流规则已定，后续里程碑接事件源时直接启用。
/// `diskFull` / `cpuSustainedHigh` 已由 M13.5 的 `systemAlert`（阈值可配）覆盖并移出本表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeferredEvent {
    pub id: &'static str,
    pub title: &'static str,
    pub default_enabled: bool,
    pub throttle: Throttle,
    pub reason: &'static str,
}

pub const DEFERRED_EVENTS: [DeferredEvent; 2] = [
    DeferredEvent {
        id: "networkDisconnected",
        title: "网络断连",
        default_enabled: false,
        throttle: Throttle::new(60_000, 10, true),
        reason: "契约 §5：面板已有链路表达，系统通知噪音大",
    },
    DeferredEvent {
        id: "snipSaveFailed",
        title: "截图保存失败",
        default_enabled: false,
        throttle: Throttle::new(10_000, 30, false),
        reason: "契约 §5：不塞进 snipCaptured，M8 走日志 + 面板提示条",
    },
];

#[cfg(test)]
mod tests;
