//! 贴图窗位图变换与锚点缩放：纯逻辑，无平台依赖。
//!
//! `1`–`6` 语义（契约 §1.9）：`1` 顺时针 90°、`2` 逆时针 90°、`3` 水平镜像、
//! `4` 垂直镜像、`5` 灰度、`6` 反色（反色为对合，连按两次回原图）。
//! 旋转 90/180/270 由连按 `1`（或 `2`）累积，`rotated` 只用于状态展示。

use crate::snip::geometry::{Point, Rect};

/// 贴图窗键位缩放步长（`+` / `-`，以中心为锚）。
pub const PIN_KEY_ZOOM_STEP: f64 = 1.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinTransform {
    RotateCw,
    RotateCcw,
    MirrorH,
    MirrorV,
    Grayscale,
    Invert,
}

impl PinTransform {
    /// 键位字面量：`1`–`6`。
    pub fn from_key(key: char) -> Option<Self> {
        match key {
            '1' => Some(Self::RotateCw),
            '2' => Some(Self::RotateCcw),
            '3' => Some(Self::MirrorH),
            '4' => Some(Self::MirrorV),
            '5' => Some(Self::Grayscale),
            '6' => Some(Self::Invert),
            _ => None,
        }
    }

    pub fn key(self) -> char {
        match self {
            Self::RotateCw => '1',
            Self::RotateCcw => '2',
            Self::MirrorH => '3',
            Self::MirrorV => '4',
            Self::Grayscale => '5',
            Self::Invert => '6',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RotateCw => "顺时针 90°",
            Self::RotateCcw => "逆时针 90°",
            Self::MirrorH => "水平镜像",
            Self::MirrorV => "垂直镜像",
            Self::Grayscale => "灰度",
            Self::Invert => "反色",
        }
    }

    /// 是否交换宽高（两种 90° 旋转会）。
    pub fn swaps_axes(self) -> bool {
        matches!(self, Self::RotateCw | Self::RotateCcw)
    }
}

/// RGBA8 位图缓冲（贴图窗变换用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaBuffer {
    /// 长度不足的输入按透明补齐，超出的截断，保证 `len == w * h * 4`。
    pub fn new(width: u32, height: u32, mut pixels: Vec<u8>) -> Self {
        let expected = (width as usize) * (height as usize) * 4;
        if pixels.len() < expected {
            pixels.resize(expected, 0);
        } else if pixels.len() > expected {
            pixels.truncate(expected);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let index = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
            self.pixels[index + 3],
        ]
    }

    /// 应用一次变换；旋转会交换宽高。
    pub fn apply(&mut self, transform: PinTransform) {
        if self.is_empty() {
            return;
        }
        match transform {
            PinTransform::RotateCw => *self = self.rotated_cw(),
            PinTransform::RotateCcw => *self = self.rotated_ccw(),
            PinTransform::MirrorH => self.mirror_h(),
            PinTransform::MirrorV => self.mirror_v(),
            PinTransform::Grayscale => self.grayscale(),
            PinTransform::Invert => self.invert(),
        }
    }

    pub fn rotated_cw(&self) -> Self {
        let width = self.height;
        let height = self.width;
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        for y in 0..self.height {
            for x in 0..self.width {
                let target_x = self.height - 1 - y;
                let target_y = x;
                let source = self.pixel(x, y);
                let index = ((target_y as usize) * (width as usize) + (target_x as usize)) * 4;
                pixels[index..index + 4].copy_from_slice(&source);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn rotated_ccw(&self) -> Self {
        let width = self.height;
        let height = self.width;
        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        for y in 0..self.height {
            for x in 0..self.width {
                let target_x = y;
                let target_y = self.width - 1 - x;
                let source = self.pixel(x, y);
                let index = ((target_y as usize) * (width as usize) + (target_x as usize)) * 4;
                pixels[index..index + 4].copy_from_slice(&source);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn mirror_h(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width / 2 {
                let mirror = self.width - 1 - x;
                let a = self.pixel(x, y);
                let b = self.pixel(mirror, y);
                self.write(x, y, b);
                self.write(mirror, y, a);
            }
        }
    }

    pub fn mirror_v(&mut self) {
        for y in 0..self.height / 2 {
            for x in 0..self.width {
                let mirror = self.height - 1 - y;
                let a = self.pixel(x, y);
                let b = self.pixel(x, mirror);
                self.write(x, y, b);
                self.write(x, mirror, a);
            }
        }
    }

    pub fn grayscale(&mut self) {
        for index in (0..self.pixels.len()).step_by(4) {
            let luma = (0.299 * f64::from(self.pixels[index])
                + 0.587 * f64::from(self.pixels[index + 1])
                + 0.114 * f64::from(self.pixels[index + 2]))
            .round()
            .clamp(0.0, 255.0) as u8;
            self.pixels[index] = luma;
            self.pixels[index + 1] = luma;
            self.pixels[index + 2] = luma;
        }
    }

    pub fn invert(&mut self) {
        for index in (0..self.pixels.len()).step_by(4) {
            self.pixels[index] = 255 - self.pixels[index];
            self.pixels[index + 1] = 255 - self.pixels[index + 1];
            self.pixels[index + 2] = 255 - self.pixels[index + 2];
        }
    }

    fn write(&mut self, x: u32, y: u32, value: [u8; 4]) {
        let index = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        self.pixels[index..index + 4].copy_from_slice(&value);
    }
}

/// 以 `anchor`（与 `frame` 同坐标系）为锚点按 `ratio` 缩放矩形：锚点下的内容点不动。
pub fn zoom_around(frame: Rect, anchor: Point, ratio: f64) -> Rect {
    if !ratio.is_finite() || ratio <= 0.0 {
        return frame;
    }
    let width = frame.w * ratio;
    let height = frame.h * ratio;
    let x = anchor.x - (anchor.x - frame.x) * ratio;
    let y = anchor.y - (anchor.y - frame.y) * ratio;
    Rect::new(x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RgbaBuffer {
        // 2x2：左上红、右上绿、左下蓝、右下白
        let pixels = vec![
            255, 0, 0, 255, // (0,0)
            0, 255, 0, 255, // (1,0)
            0, 0, 255, 255, // (0,1)
            255, 255, 255, 255, // (1,1)
        ];
        RgbaBuffer::new(2, 2, pixels)
    }

    fn at(buffer: &RgbaBuffer, x: u32, y: u32) -> [u8; 4] {
        buffer.pixel(x, y)
    }

    #[test]
    fn transform_keys_match_contract() {
        assert_eq!(PinTransform::from_key('1'), Some(PinTransform::RotateCw));
        assert_eq!(PinTransform::from_key('2'), Some(PinTransform::RotateCcw));
        assert_eq!(PinTransform::from_key('3'), Some(PinTransform::MirrorH));
        assert_eq!(PinTransform::from_key('4'), Some(PinTransform::MirrorV));
        assert_eq!(PinTransform::from_key('5'), Some(PinTransform::Grayscale));
        assert_eq!(PinTransform::from_key('6'), Some(PinTransform::Invert));
        assert_eq!(PinTransform::from_key('7'), None);
        for transform in [PinTransform::RotateCw, PinTransform::RotateCcw] {
            assert!(transform.swaps_axes());
            assert_eq!(PinTransform::from_key(transform.key()), Some(transform));
        }
    }

    #[test]
    fn rotate_cw_maps_corners_and_swaps_axes() {
        let rotated = sample().rotated_cw();
        // 原 (0,0) 红 → 新 (1,0)
        assert_eq!(at(&rotated, 1, 0), [255, 0, 0, 255]);
        // 原 (1,0) 绿 → 新 (1,1)
        assert_eq!(at(&rotated, 1, 1), [0, 255, 0, 255]);
        // 原 (0,1) 蓝 → 新 (0,0)
        assert_eq!(at(&rotated, 0, 0), [0, 0, 255, 255]);
        assert_eq!((rotated.width, rotated.height), (2, 2));

        let wide = RgbaBuffer::new(3, 1, vec![0; 12]);
        let tall = wide.rotated_cw();
        assert_eq!((tall.width, tall.height), (1, 3));
    }

    #[test]
    fn rotate_ccw_is_the_inverse_of_cw() {
        let buffer = RgbaBuffer::new(3, 2, (0..24).collect());
        let round_trip = buffer.rotated_cw().rotated_ccw();
        assert_eq!(round_trip, buffer);
        // 连按两次 = 180°：四角互换
        let twice = sample().rotated_cw().rotated_cw();
        assert_eq!(at(&twice, 0, 0), at(&sample(), 1, 1));
        assert_eq!(at(&twice, 1, 1), at(&sample(), 0, 0));
    }

    #[test]
    fn mirrors_swap_the_expected_edges() {
        let mut horizontal = sample();
        horizontal.mirror_h();
        assert_eq!(at(&horizontal, 0, 0), [0, 255, 0, 255]);
        assert_eq!(at(&horizontal, 1, 0), [255, 0, 0, 255]);

        let mut vertical = sample();
        vertical.mirror_v();
        assert_eq!(at(&vertical, 0, 0), [0, 0, 255, 255]);
        assert_eq!(at(&vertical, 0, 1), [255, 0, 0, 255]);

        // 对合：两次镜像回原图
        horizontal.mirror_h();
        vertical.mirror_v();
        assert_eq!(horizontal, sample());
        assert_eq!(vertical, sample());
    }

    #[test]
    fn grayscale_keeps_alpha_and_luma_of_white_black() {
        let mut buffer = RgbaBuffer::new(2, 1, vec![255, 255, 255, 128, 0, 0, 0, 64]);
        buffer.grayscale();
        assert_eq!(buffer.pixels[0..4], [255, 255, 255, 128]);
        assert_eq!(buffer.pixels[4..8], [0, 0, 0, 64]);
    }

    #[test]
    fn invert_is_an_involution_and_keeps_alpha() {
        let mut buffer = RgbaBuffer::new(1, 1, vec![10, 20, 30, 40]);
        buffer.invert();
        assert_eq!(buffer.pixels, vec![245, 235, 225, 40]);
        buffer.invert();
        assert_eq!(buffer.pixels, vec![10, 20, 30, 40]);
    }

    #[test]
    fn apply_dispatches_each_transform() {
        let mut buffer = sample();
        buffer.apply(PinTransform::MirrorH);
        assert_eq!(at(&buffer, 0, 0), [0, 255, 0, 255]);
        buffer.apply(PinTransform::RotateCw);
        assert_eq!((buffer.width, buffer.height), (2, 2));
        buffer.apply(PinTransform::Grayscale);
        assert_eq!(buffer.pixels[0], buffer.pixels[1]);
    }

    #[test]
    fn zoom_around_keeps_anchor_pixel_fixed() {
        let frame = Rect::new(100.0, 100.0, 200.0, 100.0);
        let anchor = Point::new(150.0, 150.0);
        let zoomed = zoom_around(frame, anchor, 2.0);
        assert_eq!(zoomed, Rect::new(50.0, 50.0, 400.0, 200.0));
        // 锚点在本地点上的相对位置不变：
        // (150-100)/200 = 0.25 → (150-50)/400 = 0.25
        let before = (anchor.x - frame.x) / frame.w;
        let after = (anchor.x - zoomed.x) / zoomed.w;
        assert!((before - after).abs() < 1e-12);
        let before_y = (anchor.y - frame.y) / frame.h;
        let after_y = (anchor.y - zoomed.y) / zoomed.h;
        assert!((before_y - after_y).abs() < 1e-12);

        // 缩小以中心为锚时尺寸减半、中心不动
        let center = Point::new(200.0, 150.0);
        let shrunk = zoom_around(frame, center, 0.5);
        assert_eq!(shrunk, Rect::new(150.0, 125.0, 100.0, 50.0));

        // 非法比例原样返回
        assert_eq!(zoom_around(frame, anchor, f64::NAN), frame);
        assert_eq!(zoom_around(frame, anchor, 0.0), frame);
    }

    #[test]
    fn key_zoom_step_matches_contract() {
        assert!((PIN_KEY_ZOOM_STEP - 1.2).abs() < 1e-12);
    }
}
