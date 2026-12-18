//! 贴图窗纯状态：缩放 / 透明度钳制、拖动冷却期、关闭恢复池。
//!
//! 只做数字与内存结构；窗口创建与画面变换在平台层。

use std::collections::{HashSet, VecDeque};

use crate::snip::geometry::Rect;
use crate::snip::pin_content::PinContent;

/// 贴图缩放下限（契约未取证，与标注上限对齐取 20×，下限 0.1）。
pub const PIN_SCALE_MIN: f64 = 0.1;
pub const PIN_SCALE_MAX: f64 = 20.0;
/// 裸滚轮缩放步长（乘法）。
pub const PIN_SCALE_STEP: f64 = 1.07;
/// 缩略图缩放。
pub const PIN_THUMBNAIL_SCALE: f64 = 0.3;

pub const PIN_ALPHA_MIN: f64 = 0.05;
pub const PIN_ALPHA_MAX: f64 = 1.0;
pub const PIN_ALPHA_STEP: f64 = 0.1;
/// 移动后透明度冷却期（机械滚轮抖动防护；时长未取证，取 200ms）。
pub const PIN_ALPHA_COOLDOWN_MS: i64 = 200;

pub const PIN_RECOVER_LIMIT_MIN: usize = 1;
pub const PIN_RECOVER_LIMIT_MAX: usize = 10;

/// 缩放钳制；非有限值退回 1.0。
pub fn clamp_pin_scale(scale: f64) -> f64 {
    if !scale.is_finite() {
        return 1.0;
    }
    scale.clamp(PIN_SCALE_MIN, PIN_SCALE_MAX)
}

/// 滚轮缩放：以 1.07 的 steps 次幂乘法步进。
pub fn scroll_scale(scale: f64, steps: f64) -> f64 {
    if !steps.is_finite() {
        return clamp_pin_scale(scale);
    }
    clamp_pin_scale(scale * PIN_SCALE_STEP.powf(steps))
}

/// 透明度钳制；非有限值退回 1.0。
pub fn clamp_alpha(alpha: f64) -> f64 {
    if !alpha.is_finite() {
        return 1.0;
    }
    let clamped = alpha.clamp(PIN_ALPHA_MIN, PIN_ALPHA_MAX);
    (clamped * 100.0).round() / 100.0
}

/// ⌃+滚轮 / ⌃+加号：按 0.1 步进。
pub fn adjust_alpha(alpha: f64, steps: f64) -> f64 {
    if !steps.is_finite() {
        return clamp_alpha(alpha);
    }
    clamp_alpha(alpha + PIN_ALPHA_STEP * steps)
}

/// 关闭可恢复张数：夹到 1..=10。
pub fn clamp_recover_limit(limit: usize) -> usize {
    limit.clamp(PIN_RECOVER_LIMIT_MIN, PIN_RECOVER_LIMIT_MAX)
}

/// 拖动中与移动后冷却期内禁止改透明度。
pub fn alpha_locked(dragging: bool, last_drag_ms: i64, now_ms: i64) -> bool {
    dragging || now_ms.saturating_sub(last_drag_ms) < PIN_ALPHA_COOLDOWN_MS
}

#[derive(Clone, Debug, PartialEq)]
pub struct PinState {
    pub id: u64,
    pub image_key: String,
    /// 内容来源类型（贴图位图统一渲染后存位图；类型只作元信息）。
    pub content: PinContent,
    pub frame: Rect,
    pub scale: f64,
    pub alpha: f64,
    pub thumbnail: bool,
    /// 旋转次数（1 / 2 / 3 各 90°），0 表示未旋转。
    pub rotated: u8,
    pub source_text: Option<String>,
    /// 分组 id（None = 不参与分组；同一组的贴图一起显隐 / 关闭）。
    pub group: Option<String>,
    /// 鼠标穿透：窗口不接收鼠标事件，靠贴图热键找回普通态。
    pub click_through: bool,
}

impl PinState {
    pub fn new(id: u64, image_key: impl Into<String>, frame: Rect) -> Self {
        Self {
            id,
            image_key: image_key.into(),
            content: PinContent::Image,
            frame,
            scale: 1.0,
            alpha: 1.0,
            thumbnail: false,
            rotated: 0,
            source_text: None,
            group: None,
            click_through: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClosedPin {
    pub id: u64,
    pub image_key: String,
    pub content: PinContent,
    pub frame: Rect,
    pub scale: f64,
    pub alpha: f64,
    pub rotated: u8,
    pub group: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PinRegistry {
    pins: Vec<PinState>,
    recently_closed: VecDeque<ClosedPin>,
    hidden: bool,
    /// 处于隐藏态的贴图分组（重启后按清单恢复）。
    hidden_groups: HashSet<String>,
    recover_limit: usize,
}

impl PinRegistry {
    pub fn new(recover_limit: usize) -> Self {
        Self {
            pins: Vec::new(),
            recently_closed: VecDeque::new(),
            hidden: false,
            hidden_groups: HashSet::new(),
            recover_limit: clamp_recover_limit(recover_limit),
        }
    }

    pub fn pins(&self) -> &[PinState] {
        &self.pins
    }

    /// 原地更新窗口几何/缩放/透明度时用。
    pub fn pins_mut(&mut self) -> &mut [PinState] {
        &mut self.pins
    }

    pub fn len(&self) -> usize {
        self.pins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
    }

    pub fn recently_closed(&self) -> &VecDeque<ClosedPin> {
        &self.recently_closed
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn recover_limit(&self) -> usize {
        self.recover_limit
    }

    pub fn set_recover_limit(&mut self, limit: usize) {
        self.recover_limit = clamp_recover_limit(limit);
        self.trim_closed();
    }

    pub fn add(&mut self, pin: PinState) {
        self.pins.push(pin);
    }

    /// 关闭：移入恢复池并裁剪到上限；找不到返回 false。
    pub fn close(&mut self, id: u64) -> bool {
        let Some(index) = self.pins.iter().position(|pin| pin.id == id) else {
            return false;
        };
        let pin = self.pins.remove(index);
        self.recently_closed.push_back(ClosedPin {
            id: pin.id,
            image_key: pin.image_key,
            content: pin.content,
            frame: pin.frame,
            scale: pin.scale,
            alpha: pin.alpha,
            rotated: pin.rotated,
            group: pin.group,
        });
        self.trim_closed();
        true
    }

    /// 取出最近关闭的一张（不加入在屏列表；窗口层按 ClosedPin 重建窗口后再 add）。
    pub fn take_closed(&mut self) -> Option<ClosedPin> {
        self.recently_closed.pop_back()
    }

    /// 恢复最近关闭的一张；池空返回 None。
    pub fn restore(&mut self) -> Option<PinState> {
        let closed = self.take_closed()?;
        let pin = PinState {
            id: closed.id,
            image_key: closed.image_key,
            content: closed.content,
            frame: closed.frame,
            scale: closed.scale,
            alpha: closed.alpha,
            thumbnail: false,
            rotated: 0,
            source_text: None,
            group: closed.group,
            click_through: false,
        };
        self.pins.push(pin.clone());
        Some(pin)
    }

    /// 彻底销毁：不进恢复池。
    pub fn destroy(&mut self, id: u64) -> bool {
        match self.pins.iter().position(|pin| pin.id == id) {
            Some(index) => {
                self.pins.remove(index);
                true
            }
            None => false,
        }
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    pub fn toggle_hidden(&mut self) -> bool {
        self.hidden = !self.hidden;
        self.hidden
    }

    /// 分组可见性：全局隐藏优先；分组隐藏只影响该组成员。
    pub fn pin_hidden(&self, pin: &PinState) -> bool {
        self.hidden
            || pin
                .group
                .as_deref()
                .is_some_and(|group| self.group_hidden(group))
    }

    pub fn group_hidden(&self, group: &str) -> bool {
        self.hidden_groups.contains(group)
    }

    /// 设置分组显隐；空分组名忽略。返回是否有变化。
    pub fn set_group_hidden(&mut self, group: &str, hidden: bool) -> bool {
        if group.is_empty() {
            return false;
        }
        if hidden {
            self.hidden_groups.insert(group.to_string())
        } else {
            self.hidden_groups.remove(group)
        }
    }

    pub fn hidden_groups(&self) -> Vec<String> {
        let mut groups: Vec<String> = self.hidden_groups.iter().cloned().collect();
        groups.sort();
        groups
    }

    pub fn group_members(&self, group: &str) -> Vec<u64> {
        self.pins
            .iter()
            .filter(|pin| pin.group.as_deref() == Some(group))
            .map(|pin| pin.id)
            .collect()
    }

    /// 分组关闭：成员一起进恢复池。返回被关闭的 id（按列表顺序）。
    pub fn close_group(&mut self, group: &str) -> Vec<u64> {
        let ids = self.group_members(group);
        for id in &ids {
            self.close(*id);
        }
        ids
    }

    /// 设置单张贴图的鼠标穿透态；找不到返回 false。
    pub fn set_click_through(&mut self, id: u64, enabled: bool) -> bool {
        match self.pins.iter_mut().find(|pin| pin.id == id) {
            Some(pin) => {
                pin.click_through = enabled;
                true
            }
            None => false,
        }
    }

    pub fn click_through_ids(&self) -> Vec<u64> {
        self.pins
            .iter()
            .filter(|pin| pin.click_through)
            .map(|pin| pin.id)
            .collect()
    }

    /// 把所有穿透贴图找回普通态；返回改动的张数。
    pub fn release_click_through(&mut self) -> usize {
        let mut released = 0;
        for pin in &mut self.pins {
            if pin.click_through {
                pin.click_through = false;
                released += 1;
            }
        }
        released
    }

    /// 屏幕增删 / 分辨率变化后把窗口夹回屏内。
    pub fn clamp_to_screen(&mut self, screen: Rect) {
        for pin in &mut self.pins {
            pin.frame = clamp_frame(pin.frame, screen);
        }
    }

    fn trim_closed(&mut self) {
        while self.recently_closed.len() > self.recover_limit {
            self.recently_closed.pop_front();
        }
    }
}

fn clamp_frame(frame: Rect, screen: Rect) -> Rect {
    let x = frame.x.min(screen.max_x() - frame.w).max(screen.min_x());
    let y = frame.y.min(screen.max_y() - frame.h).max(screen.min_y());
    Rect::new(x, y, frame.w, frame.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(id: u64) -> PinState {
        PinState::new(id, format!("img-{id}"), Rect::new(0.0, 0.0, 100.0, 100.0))
    }

    #[test]
    fn scale_clamps_to_bounds() {
        assert!((clamp_pin_scale(1.0) - 1.0).abs() < 1e-12);
        assert!((clamp_pin_scale(0.0) - PIN_SCALE_MIN).abs() < 1e-12);
        assert!((clamp_pin_scale(99.0) - PIN_SCALE_MAX).abs() < 1e-12);
        assert!((clamp_pin_scale(f64::NAN) - 1.0).abs() < 1e-12);
        assert!((scroll_scale(1.0, 1.0) - PIN_SCALE_STEP).abs() < 1e-12);
        assert!((scroll_scale(1.0, -100.0) - PIN_SCALE_MIN).abs() < 1e-12);
        assert!((scroll_scale(1.0, 100.0) - PIN_SCALE_MAX).abs() < 1e-12);
    }

    #[test]
    fn alpha_clamps_at_five_percent_floor() {
        assert!((clamp_alpha(1.0) - 1.0).abs() < 1e-12);
        assert!((clamp_alpha(0.0) - PIN_ALPHA_MIN).abs() < 1e-12);
        assert!((clamp_alpha(0.04) - PIN_ALPHA_MIN).abs() < 1e-12);
        assert!((clamp_alpha(-3.0) - PIN_ALPHA_MIN).abs() < 1e-12);
        assert!((clamp_alpha(2.0) - PIN_ALPHA_MAX).abs() < 1e-12);
        assert!((clamp_alpha(f64::NAN) - PIN_ALPHA_MAX).abs() < 1e-12);
    }

    #[test]
    fn alpha_steps_by_a_tenth() {
        assert!((adjust_alpha(0.5, 1.0) - 0.6).abs() < 1e-9);
        assert!((adjust_alpha(0.5, -1.0) - 0.4).abs() < 1e-9);
        assert!((adjust_alpha(0.98, 1.0) - 1.0).abs() < 1e-12);
        assert!((adjust_alpha(0.06, -1.0) - PIN_ALPHA_MIN).abs() < 1e-12);
    }

    #[test]
    fn alpha_is_locked_while_dragging_and_during_cooldown() {
        let now = 10_000;
        assert!(alpha_locked(true, now, now));
        assert!(alpha_locked(false, now - 100, now));
        assert!(!alpha_locked(false, now - PIN_ALPHA_COOLDOWN_MS, now));
        assert!(!alpha_locked(false, now - 500, now));
    }

    #[test]
    fn recover_limit_clamps_and_trims_pool() {
        assert_eq!(clamp_recover_limit(0), 1);
        assert_eq!(clamp_recover_limit(3), 3);
        assert_eq!(clamp_recover_limit(99), 10);

        let mut registry = PinRegistry::new(1);
        registry.add(pin(1));
        registry.add(pin(2));
        assert!(registry.close(1));
        assert!(registry.close(2));
        assert_eq!(registry.recently_closed().len(), 1);
        // 上限 1：只保留最近关闭的一张
        assert_eq!(registry.recently_closed().front().map(|p| p.id), Some(2));
        assert!(registry.is_empty());
    }

    #[test]
    fn restore_returns_the_most_recently_closed() {
        let mut registry = PinRegistry::new(10);
        registry.add(pin(1));
        registry.add(pin(2));
        registry.close(1);
        registry.close(2);
        let restored = registry.restore().unwrap();
        assert_eq!(restored.id, 2);
        assert_eq!(registry.len(), 1);
        assert_eq!(registry.restore().map(|p| p.id), Some(1));
        assert_eq!(registry.restore(), None);
    }

    #[test]
    fn close_and_restore_keep_content_kind() {
        let mut registry = PinRegistry::new(10);
        let mut text = pin(1);
        text.content = PinContent::Text {
            text: "你好".into(),
        };
        let mut file = pin(2);
        file.content = PinContent::File {
            path: "/tmp/a.png".into(),
        };
        registry.add(text);
        registry.add(file);
        assert!(registry.close(1));
        assert!(registry.close(2));
        assert_eq!(
            registry
                .recently_closed()
                .front()
                .map(|pin| pin.content.clone()),
            Some(PinContent::Text {
                text: "你好".into()
            })
        );
        let restored = registry.restore().unwrap();
        assert_eq!(
            restored.content,
            PinContent::File {
                path: "/tmp/a.png".into()
            }
        );
        let restored = registry.restore().unwrap();
        assert_eq!(
            restored.content,
            PinContent::Text {
                text: "你好".into()
            }
        );
    }

    #[test]
    fn destroy_skips_the_recover_pool() {
        let mut registry = PinRegistry::new(10);
        registry.add(pin(1));
        assert!(registry.destroy(1));
        assert!(!registry.destroy(1));
        assert!(registry.recently_closed().is_empty());
    }

    #[test]
    fn hidden_toggle_and_screen_clamp() {
        let mut registry = PinRegistry::new(1);
        assert!(registry.toggle_hidden());
        assert!(registry.is_hidden());
        assert!(!registry.toggle_hidden());

        registry.add(PinState::new(
            1,
            "img",
            Rect::new(1400.0, 900.0, 400.0, 400.0),
        ));
        registry.clamp_to_screen(Rect::new(0.0, 0.0, 1512.0, 982.0));
        let frame = registry.pins()[0].frame;
        assert_eq!(frame, Rect::new(1112.0, 582.0, 400.0, 400.0));

        // 比屏还大时贴左上角
        let mut registry = PinRegistry::new(1);
        registry.add(PinState::new(
            2,
            "img",
            Rect::new(-100.0, -100.0, 2000.0, 2000.0),
        ));
        registry.clamp_to_screen(Rect::new(0.0, 0.0, 1512.0, 982.0));
        assert_eq!(
            registry.pins()[0].frame,
            Rect::new(0.0, 0.0, 2000.0, 2000.0)
        );
    }
}

#[cfg(test)]
mod group_and_click_through_tests {
    use super::*;

    fn grouped(id: u64, group: Option<&str>) -> PinState {
        let mut pin = PinState::new(id, format!("pin-{id}"), Rect::new(0.0, 0.0, 100.0, 100.0));
        pin.group = group.map(str::to_string);
        pin
    }

    #[test]
    fn group_hides_and_closes_only_its_members() {
        let mut registry = PinRegistry::new(10);
        registry.add(grouped(1, Some("a")));
        registry.add(grouped(2, Some("b")));
        registry.add(grouped(3, Some("a")));
        registry.add(grouped(4, None));
        assert_eq!(registry.group_members("a"), vec![1, 3]);
        assert!(registry.set_group_hidden("a", true));
        assert!(registry.group_hidden("a"));
        assert!(registry.pin_hidden(&registry.pins()[0]));
        assert!(!registry.pin_hidden(&registry.pins()[1]));
        assert!(registry.set_group_hidden("a", false));
        assert!(!registry.group_hidden("a"));
        let closed = registry.close_group("a");
        assert_eq!(closed, vec![1, 3]);
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.recently_closed().len(), 2);
    }

    #[test]
    fn click_through_toggles_and_releases_every_pin() {
        let mut registry = PinRegistry::new(2);
        registry.add(grouped(1, None));
        registry.add(grouped(2, None));
        assert!(registry.set_click_through(1, true));
        assert!(registry.set_click_through(2, true));
        assert!(!registry.set_click_through(9, true));
        assert_eq!(registry.click_through_ids(), vec![1, 2]);
        // 关闭一张后，穿透状态不跟随恢复池；另一张仍可被热键找回。
        registry.close(1);
        assert_eq!(registry.click_through_ids(), vec![2]);
        assert_eq!(registry.release_click_through(), 1);
        assert!(registry.click_through_ids().is_empty());
        assert_eq!(registry.release_click_through(), 0);
        let restored = registry.restore().unwrap();
        assert!(!restored.click_through);
    }
}
