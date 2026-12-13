//! 截图几何：点矩形、取整、交叠与像素换算。纯函数，无平台 API。
//!
//! 坐标一律「左上原点、单位点」的全局 CG 坐标；覆盖层本地点由调用方减去屏原点。

/// 点坐标矩形（左上原点，可为负）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SnipRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl SnipRect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// 拖拽起止点 → 归一矩形（反向拖拽也不出负宽高）。
    pub fn from_corners(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            x: x1.min(x2),
            y: y1.min(y2),
            w: (x2 - x1).abs(),
            h: (y2 - y1).abs(),
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    /// 取整到整点：原点向下取整、右下边向上取整（与 `CGRectIntegral` 同口径）。
    ///
    /// 实测：`screencapture -R 10.5,10.5,99.7,99.7` 输出 202px（=101pt·2x），
    /// 即按 floor 原点 + ceil 右/下边处理，本函数与该行为对齐。
    pub fn integral(&self) -> Self {
        let left = self.x.floor();
        let top = self.y.floor();
        Self {
            x: left,
            y: top,
            w: self.right().ceil() - left,
            h: self.bottom().ceil() - top,
        }
    }

    /// 与另一矩形的交叠；无交叠（或退化）返回 None。
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        let rect = Self {
            x,
            y,
            w: right - x,
            h: bottom - y,
        };
        (!rect.is_empty()).then_some(rect)
    }

    /// 半开区间命中：左/上含、右/下不含。
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// 点矩形 → 像素尺寸（按缩放比四舍五入，至少 1px）。
    pub fn pixel_size(&self, scale: f64) -> (u32, u32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let w = (self.w * scale).round().max(1.0) as u32;
        let h = (self.h * scale).round().max(1.0) as u32;
        (w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integral_matches_screencapture_cli() {
        // 实测样本：screencapture -R 10.5,10.5,99.7,99.7 → 202x202 px @2x
        let rect = SnipRect::new(10.5, 10.5, 99.7, 99.7).integral();
        assert_eq!(rect, SnipRect::new(10.0, 10.0, 101.0, 101.0));
        assert_eq!(rect.pixel_size(2.0), (202, 202));
    }

    #[test]
    fn integral_handles_negative_secondary_display() {
        let rect = SnipRect::new(-1200.5, -50.2, 100.2, 50.2).integral();
        assert_eq!(rect, SnipRect::new(-1201.0, -51.0, 101.0, 51.0));
    }

    #[test]
    fn intersection_clips_to_display() {
        let display = SnipRect::new(0.0, 0.0, 1512.0, 982.0);
        let partly = SnipRect::new(-50.0, -50.0, 100.0, 100.0);
        assert_eq!(
            partly.intersection(&display),
            Some(SnipRect::new(0.0, 0.0, 50.0, 50.0))
        );
        let outside = SnipRect::new(-100.0, -100.0, 50.0, 50.0);
        assert_eq!(outside.intersection(&display), None);
    }

    #[test]
    fn corners_normalize_reverse_drag() {
        assert_eq!(
            SnipRect::from_corners(100.0, 80.0, 20.0, 10.0),
            SnipRect::new(20.0, 10.0, 80.0, 70.0)
        );
        assert!(SnipRect::from_corners(5.0, 5.0, 5.0, 9.0).is_empty());
    }

    #[test]
    fn contains_is_half_open() {
        let rect = SnipRect::new(10.0, 10.0, 100.0, 50.0);
        assert!(rect.contains(10.0, 10.0));
        assert!(rect.contains(109.9, 59.9));
        assert!(!rect.contains(110.0, 30.0));
        assert!(!rect.contains(30.0, 60.0));
    }

    #[test]
    fn pixel_size_follows_scale() {
        let rect = SnipRect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(rect.pixel_size(2.0), (200, 100));
        assert_eq!(rect.pixel_size(1.0), (100, 50));
        assert_eq!(SnipRect::new(0.0, 0.0, 0.2, 0.2).pixel_size(2.0), (1, 1));
    }
}
