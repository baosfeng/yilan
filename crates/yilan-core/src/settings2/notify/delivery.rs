//! 通知投递计划（纯逻辑）：把事件偏好 + 系统授权状态翻译成「发不发系统通知 / 播不播声音 / 触不触觉」。
//!
//! 桌面端只按本计划执行，不在投递层另写分支；预览与真实投递共用同一计划。
//! 口径（契约 §2 事件行 + §5）：`banner` / `bannerSound` 才发系统通知（且事件本身支持系统通知、
//! 且系统已授权）；`bannerSound` / `sound` 才发声；`haptic=standard` 才触觉。
//! `enabled=false` 三个通道全部关闭；未授权只关掉系统通知，声音与触觉照常。

use super::ResolvedEventConfig;

/// 音效来源：内建（系统内建音）或自定义（音效库内第一个自定义文件）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKind {
    Builtin,
    Custom,
}

/// 一次投递实际要走的通道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryPlan {
    pub system_notification: bool,
    pub sound: Option<SoundKind>,
    pub haptic: bool,
}

impl DeliveryPlan {
    /// 三个通道都不需要执行：投递层据此跳过节流与权限查询。
    pub fn is_empty(&self) -> bool {
        !self.system_notification && self.sound.is_none() && !self.haptic
    }
}

/// 由合并后的事件配置与「系统通知是否已授权」得出投递计划。
pub fn delivery_plan(config: &ResolvedEventConfig, authorized: bool) -> DeliveryPlan {
    if !config.enabled {
        return DeliveryPlan {
            system_notification: false,
            sound: None,
            haptic: false,
        };
    }
    let presentation = config.presentation;
    let wants_banner = matches!(presentation, "banner" | "bannerSound");
    let wants_sound = matches!(presentation, "bannerSound" | "sound");
    DeliveryPlan {
        system_notification: wants_banner && config.system_notification && authorized,
        sound: wants_sound.then(|| {
            if config.sound == "custom" {
                SoundKind::Custom
            } else {
                SoundKind::Builtin
            }
        }),
        haptic: config.haptic == "standard",
    }
}
