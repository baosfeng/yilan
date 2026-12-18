//! 标注数据模型：图元、样式与字号解耦、退化判定与序号分配。
//!
//! 标注只存**本地点**（相对选区左上角），样式与字号互不派生：
//! 线宽变化不影响字号，字号变化不影响线宽。

use crate::snip::geometry::{Point, Rect, DEGENERATE_SIDE};

/// 契约 §1.6 的十种可绘制图元 + M11.4 的聚光灯 / 水印 + M16.3 的放大镜
/// + M16.4 的气泡 / 贴纸 / 擦除。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationKind {
    Rectangle,
    Ellipse,
    Line,
    Polyline,
    Arrow,
    Freehand,
    Mosaic,
    Blur,
    Text,
    Number,
    /// 聚光灯：区域内保持原样，区域外压暗（羽化可调）。
    Spotlight,
    /// 水印：九宫格定位的文字，透明度取自 `Style::opacity`。
    Watermark,
    /// 放大镜：`start`/`end` 为气泡矩形，气泡内重绘同中心 2x 源区域的底图。
    Magnify,
    /// 气泡：`start`/`end` 为主体圆角矩形，尾巴由主体推导；`text` 为气泡文字。
    SpeechBubble,
    /// 贴纸：`start`/`end` 为目标矩形，`image` 为原始 PNG/JPEG 字节。
    Sticker,
    /// 智能擦除：轨迹型，颜色是落笔时从底图采样的 `style.color`，圆头笔刷覆盖。
    Eraser,
}

impl AnnotationKind {
    pub const ALL: [Self; 16] = [
        Self::Rectangle,
        Self::Ellipse,
        Self::Line,
        Self::Polyline,
        Self::Arrow,
        Self::Freehand,
        Self::Mosaic,
        Self::Blur,
        Self::Text,
        Self::Number,
        Self::Spotlight,
        Self::Watermark,
        Self::Magnify,
        Self::SpeechBubble,
        Self::Sticker,
        Self::Eraser,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "矩形",
            Self::Ellipse => "椭圆",
            Self::Line => "直线",
            Self::Polyline => "折线",
            Self::Arrow => "箭头",
            Self::Freehand => "画笔",
            Self::Mosaic => "马赛克",
            Self::Blur => "模糊",
            Self::Text => "文字",
            Self::Number => "序号",
            Self::Spotlight => "聚光",
            Self::Watermark => "水印",
            Self::Magnify => "放大",
            Self::SpeechBubble => "气泡",
            Self::Sticker => "贴纸",
            Self::Eraser => "擦除",
        }
    }

    /// 偏好 / 工具条配置用的稳定标识（不随文案变）。
    pub fn slug(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::Polyline => "polyline",
            Self::Arrow => "arrow",
            Self::Freehand => "freehand",
            Self::Mosaic => "mosaic",
            Self::Blur => "blur",
            Self::Text => "text",
            Self::Number => "number",
            Self::Spotlight => "spotlight",
            Self::Watermark => "watermark",
            Self::Magnify => "magnify",
            Self::SpeechBubble => "bubble",
            Self::Sticker => "sticker",
            Self::Eraser => "eraser",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.slug() == slug)
    }

    /// 轨迹型图元：几何在 `points` 里，退化为「少于 2 个点」。
    pub fn uses_points(self) -> bool {
        matches!(self, Self::Polyline | Self::Freehand | Self::Eraser)
    }

    /// 区域型图元：几何在 `start`/`end` 的矩形里。
    pub fn is_region(self) -> bool {
        matches!(
            self,
            Self::Rectangle
                | Self::Ellipse
                | Self::Mosaic
                | Self::Blur
                | Self::Spotlight
                | Self::Magnify
                | Self::SpeechBubble
                | Self::Sticker
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const RED: Self = Self::new(255, 59, 48, 255);

    /// `#RRGGBB`，alpha 非不透明时给 `#RRGGBBAA`。
    pub fn hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let raw = text.trim().trim_start_matches('#');
        if !raw.is_ascii() || (raw.len() != 6 && raw.len() != 8) {
            return None;
        }
        let byte = |range: std::ops::Range<usize>| u8::from_str_radix(&raw[range], 16).ok();
        let alpha = if raw.len() == 8 { byte(6..8)? } else { 255 };
        Some(Self::new(byte(0..2)?, byte(2..4)?, byte(4..6)?, alpha))
    }
}

/// 文字样式：字号与线宽无关，未设置时由渲染层取默认。
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub size: Option<f64>,
    pub bold: bool,
    pub family: String,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: None,
            bold: false,
            family: "system".to_string(),
        }
    }
}

/// 像素化效果参数（马赛克块边长 / 高斯模糊半径，契约默认 14）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectStyle {
    pub block: f64,
    pub blur_radius: f64,
}

impl Default for EffectStyle {
    fn default() -> Self {
        Self {
            block: 14.0,
            blur_radius: 14.0,
        }
    }
}

/// 箭头样式（M16.3 / P1-4c）：默认经典单头。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArrowStyle {
    /// 经典单头开放 V 形。
    #[default]
    Standard,
    /// 双向：两端各一个开放 V 形头。
    Double,
    /// 实心三角箭头。
    Filled,
}

impl ArrowStyle {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Double, Self::Filled];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Double => "double",
            Self::Filled => "filled",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.slug() == slug)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub color: Rgba,
    pub line_width: f64,
    pub filled: bool,
    pub dashed: bool,
    pub text: TextStyle,
    pub effect: EffectStyle,
    /// 聚光灯羽化（pt）：0 = 硬边。
    pub feather: f64,
    /// 水印透明度（0–1）；其它图元不使用。
    pub opacity: f64,
    /// 箭头样式（仅 Arrow 使用）。
    pub arrow_style: ArrowStyle,
    /// 画笔平滑（仅 Polyline / Freehand 使用）：true = 二次曲线平滑。
    pub smooth: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: Rgba::RED,
            line_width: 3.0,
            filled: false,
            dashed: false,
            text: TextStyle::default(),
            effect: EffectStyle::default(),
            feather: 24.0,
            opacity: 0.32,
            arrow_style: ArrowStyle::Standard,
            smooth: false,
        }
    }
}

impl Style {
    /// 只改线宽，字号保持原值（两者解耦）。
    pub fn with_line_width(mut self, width: f64) -> Self {
        self.line_width = width;
        self
    }

    /// 只改字号，线宽保持原值。
    pub fn with_font_size(mut self, size: f64) -> Self {
        self.text.size = Some(size);
        self
    }
}

/// 水印九宫格锚点（slug 走 IPC，不随文案变）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WatermarkAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl WatermarkAnchor {
    pub const ALL: [Self; 9] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::MiddleLeft,
        Self::Center,
        Self::MiddleRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::TopLeft => "topLeft",
            Self::TopCenter => "topCenter",
            Self::TopRight => "topRight",
            Self::MiddleLeft => "middleLeft",
            Self::Center => "center",
            Self::MiddleRight => "middleRight",
            Self::BottomLeft => "bottomLeft",
            Self::BottomCenter => "bottomCenter",
            Self::BottomRight => "bottomRight",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|anchor| anchor.slug() == slug)
    }

    /// 0 = 左 / 1 = 中 / 2 = 右。
    pub fn column(self) -> u8 {
        match self {
            Self::TopLeft | Self::MiddleLeft | Self::BottomLeft => 0,
            Self::TopCenter | Self::Center | Self::BottomCenter => 1,
            Self::TopRight | Self::MiddleRight | Self::BottomRight => 2,
        }
    }

    /// 0 = 上 / 1 = 中 / 2 = 下。
    pub fn row(self) -> u8 {
        match self {
            Self::TopLeft | Self::TopCenter | Self::TopRight => 0,
            Self::MiddleLeft | Self::Center | Self::MiddleRight => 1,
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight => 2,
        }
    }
}

/// 一条标注。`start`/`end` 为区域与线段端点，`points` 为轨迹；两者按 `kind` 取用。
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: u64,
    pub kind: AnnotationKind,
    pub start: Point,
    pub end: Point,
    pub points: Vec<Point>,
    pub text: String,
    /// 仅贴纸使用：原始 PNG/JPEG 字节（由 DTO 的 data URL base64 解码得到）。
    pub image: Vec<u8>,
    /// 仅文字使用（⌘R 旋转 90°）。
    pub rotation: f64,
    pub style: Style,
    /// 仅水印使用：九宫格锚点。
    pub anchor: WatermarkAnchor,
    /// 同屏叠放次序，大者在上。
    pub z: i32,
}

impl Annotation {
    pub fn new(id: u64, kind: AnnotationKind, start: Point, end: Point) -> Self {
        Self {
            id,
            kind,
            start,
            end,
            points: Vec::new(),
            text: String::new(),
            image: Vec::new(),
            rotation: 0.0,
            style: Style::default(),
            anchor: WatermarkAnchor::default(),
            z: 0,
        }
    }

    pub fn stroke(id: u64, kind: AnnotationKind, points: Vec<Point>) -> Self {
        let start = points.first().copied().unwrap_or_default();
        let end = points.last().copied().unwrap_or_default();
        Self {
            points,
            ..Self::new(id, kind, start, end)
        }
    }

    pub fn text_at(id: u64, at: Point, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::new(id, AnnotationKind::Text, at, at)
        }
    }

    /// 区域矩形（区域图元有意义；轨迹图元请用 `bounds`）。
    pub fn rect(&self) -> Rect {
        Rect::between(self.start, self.end)
    }

    /// 包围盒：轨迹取所有点的并，其余取端点矩形。
    pub fn bounds(&self) -> Rect {
        if !self.kind.uses_points() || self.points.is_empty() {
            return self.rect();
        }
        let mut iter = self.points.iter();
        let first = *iter.next().unwrap_or(&self.start);
        let (mut min_x, mut min_y) = (first.x, first.y);
        let (mut max_x, mut max_y) = (first.x, first.y);
        for point in iter {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// 退化判定：文字空串、轨迹少于 2 点、区域/线段短于 2pt 都丢弃。
    pub fn is_degenerate(&self) -> bool {
        match self.kind {
            AnnotationKind::Text | AnnotationKind::Watermark => self.text.trim().is_empty(),
            AnnotationKind::Number => !matches!(self.text.trim().parse::<u32>(), Ok(n) if n > 0),
            AnnotationKind::Polyline | AnnotationKind::Freehand | AnnotationKind::Eraser => {
                self.points.len() < 2
            }
            AnnotationKind::Line | AnnotationKind::Arrow => {
                self.start.distance(self.end) < DEGENERATE_SIDE
            }
            AnnotationKind::SpeechBubble => {
                let rect = self.rect();
                self.text.trim().is_empty() || rect.w < DEGENERATE_SIDE || rect.h < DEGENERATE_SIDE
            }
            AnnotationKind::Sticker => {
                let rect = self.rect();
                self.image.is_empty() || rect.w < DEGENERATE_SIDE || rect.h < DEGENERATE_SIDE
            }
            AnnotationKind::Rectangle
            | AnnotationKind::Ellipse
            | AnnotationKind::Mosaic
            | AnnotationKind::Blur
            | AnnotationKind::Spotlight
            | AnnotationKind::Magnify => {
                let rect = self.rect();
                rect.w < DEGENERATE_SIDE || rect.h < DEGENERATE_SIDE
            }
        }
    }
}

/// 序号 = 已有最大值 + 1（空表从 1 起；删中间号不重排）。
pub fn next_number(existing: &[u32]) -> u32 {
    existing
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// 新标注的 z：当前最大 + 1。
pub fn next_z(annotations: &[Annotation]) -> i32 {
    annotations.iter().map(|a| a.z).max().unwrap_or(0) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_ann(w: f64, h: f64) -> Annotation {
        Annotation::new(
            1,
            AnnotationKind::Rectangle,
            Point::new(0.0, 0.0),
            Point::new(w, h),
        )
    }

    #[test]
    fn all_kinds_have_stable_slugs_and_labels() {
        // M6 的十种 + M11.4 的聚光灯 / 水印 + M16.3 的放大镜 + M16.4 的气泡 / 贴纸 / 擦除。
        assert_eq!(AnnotationKind::ALL.len(), 16);
        for kind in AnnotationKind::ALL {
            assert_eq!(AnnotationKind::from_slug(kind.slug()), Some(kind));
            assert!(!kind.label().is_empty());
        }
        assert_eq!(AnnotationKind::from_slug("unknown"), None);
        assert!(AnnotationKind::Freehand.uses_points());
        assert!(!AnnotationKind::Rectangle.uses_points());
        assert!(AnnotationKind::Mosaic.is_region());
        assert!(AnnotationKind::Spotlight.is_region());
        assert!(AnnotationKind::Magnify.is_region());
        assert!(!AnnotationKind::Watermark.is_region());
        assert_eq!(
            AnnotationKind::from_slug("magnify"),
            Some(AnnotationKind::Magnify)
        );
        assert_eq!(AnnotationKind::Magnify.label(), "放大");
        assert_eq!(
            AnnotationKind::from_slug("bubble"),
            Some(AnnotationKind::SpeechBubble)
        );
        assert_eq!(
            AnnotationKind::from_slug("sticker"),
            Some(AnnotationKind::Sticker)
        );
        assert_eq!(
            AnnotationKind::from_slug("eraser"),
            Some(AnnotationKind::Eraser)
        );
        assert_eq!(AnnotationKind::SpeechBubble.label(), "气泡");
        assert_eq!(AnnotationKind::Sticker.label(), "贴纸");
        assert_eq!(AnnotationKind::Eraser.label(), "擦除");
        assert!(AnnotationKind::SpeechBubble.is_region());
        assert!(AnnotationKind::Sticker.is_region());
        assert!(AnnotationKind::Eraser.uses_points());
        assert!(!AnnotationKind::Eraser.is_region());
        // 九宫格锚点 slug 稳定且全覆盖。
        assert_eq!(WatermarkAnchor::ALL.len(), 9);
        for anchor in WatermarkAnchor::ALL {
            assert_eq!(WatermarkAnchor::from_slug(anchor.slug()), Some(anchor));
        }
        assert_eq!(WatermarkAnchor::from_slug("nope"), None);
        assert_eq!(WatermarkAnchor::Center.column(), 1);
        assert_eq!(WatermarkAnchor::BottomLeft.row(), 2);
    }

    #[test]
    fn empty_text_and_short_stroke_are_degenerate() {
        let empty = Annotation::text_at(1, Point::new(10.0, 10.0), "   ");
        assert!(empty.is_degenerate());
        let filled = Annotation::text_at(2, Point::new(10.0, 10.0), "说明");
        assert!(!filled.is_degenerate());

        let one_point = Annotation::stroke(3, AnnotationKind::Freehand, vec![Point::new(1.0, 1.0)]);
        assert!(one_point.is_degenerate());
        let two_points = Annotation::stroke(
            4,
            AnnotationKind::Freehand,
            vec![Point::new(1.0, 1.0), Point::new(9.0, 9.0)],
        );
        assert!(!two_points.is_degenerate());
    }

    #[test]
    fn region_and_segment_threshold_is_two_points() {
        assert!(rect_ann(1.5, 100.0).is_degenerate());
        assert!(!rect_ann(2.0, 2.0).is_degenerate());

        let short_line = Annotation::new(
            1,
            AnnotationKind::Line,
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
        );
        assert!(short_line.is_degenerate());
        let long_line = Annotation::new(
            2,
            AnnotationKind::Line,
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
        );
        assert!(!long_line.is_degenerate());
    }

    #[test]
    fn number_needs_positive_value() {
        let mut number = Annotation::text_at(1, Point::new(0.0, 0.0), "3");
        number.kind = AnnotationKind::Number;
        assert!(!number.is_degenerate());
        number.text = "0".to_string();
        assert!(number.is_degenerate());
        number.text = "abc".to_string();
        assert!(number.is_degenerate());
    }

    #[test]
    fn next_number_is_max_plus_one() {
        assert_eq!(next_number(&[]), 1);
        assert_eq!(next_number(&[1, 2, 5]), 6);
        assert_eq!(next_number(&[3, 1]), 4);
        // 删中间号不重排：只按现有最大值推进
        assert_eq!(next_number(&[1, 3]), 4);
    }

    #[test]
    fn style_decouples_line_width_from_font_size() {
        let style = Style::default().with_font_size(18.0);
        let wider = style.clone().with_line_width(9.0);
        assert_eq!(wider.line_width, 9.0);
        assert_eq!(wider.text.size, Some(18.0));

        let bigger = wider.clone().with_font_size(24.0);
        assert_eq!(bigger.text.size, Some(24.0));
        assert_eq!(bigger.line_width, 9.0);
    }

    #[test]
    fn bounds_cover_all_stroke_points() {
        let stroke = Annotation::stroke(
            1,
            AnnotationKind::Polyline,
            vec![
                Point::new(10.0, 10.0),
                Point::new(40.0, 5.0),
                Point::new(20.0, 60.0),
            ],
        );
        assert_eq!(stroke.bounds(), Rect::new(10.0, 5.0, 30.0, 55.0));
        assert_eq!(next_z(&[]), 1);
        let mut annotated = stroke.clone();
        annotated.z = 7;
        assert_eq!(next_z(&[annotated]), 8);
    }

    #[test]
    fn hex_round_trips_with_and_without_alpha() {
        let rgb = Rgba::new(255, 59, 48, 255);
        assert_eq!(rgb.hex(), "#FF3B30");
        assert_eq!(Rgba::from_hex("#FF3B30"), Some(rgb));
        assert_eq!(Rgba::from_hex("ff3b30"), Some(rgb));

        let translucent = Rgba::new(0, 0, 0, 128);
        assert_eq!(translucent.hex(), "#00000080");
        assert_eq!(Rgba::from_hex("#00000080"), Some(translucent));
        assert_eq!(Rgba::from_hex("#12345"), None);
        assert_eq!(Rgba::from_hex("#中文色值"), None);
    }

    #[test]
    fn arrow_style_slugs_round_trip_and_defaults() {
        assert_eq!(ArrowStyle::ALL.len(), 3);
        for style in ArrowStyle::ALL {
            assert_eq!(ArrowStyle::from_slug(style.slug()), Some(style));
        }
        assert_eq!(ArrowStyle::from_slug("nope"), None);
        assert_eq!(ArrowStyle::default(), ArrowStyle::Standard);
        let style = Style::default();
        assert_eq!(style.arrow_style, ArrowStyle::Standard);
        assert!(!style.smooth, "画笔平滑默认关（保持既有直线口径）");
    }

    #[test]
    fn bubble_sticker_and_eraser_degeneracy() {
        let mut bubble = Annotation::new(
            1,
            AnnotationKind::SpeechBubble,
            Point::new(0.0, 0.0),
            Point::new(100.0, 50.0),
        );
        assert!(bubble.is_degenerate(), "空文字气泡不画");
        bubble.text = "hi".to_string();
        assert!(!bubble.is_degenerate());
        bubble.end = Point::new(1.0, 50.0);
        assert!(bubble.is_degenerate(), "主体过窄的气泡不画");

        let mut sticker = Annotation::new(
            2,
            AnnotationKind::Sticker,
            Point::new(0.0, 0.0),
            Point::new(40.0, 40.0),
        );
        assert!(sticker.is_degenerate(), "无图片字节的贴纸不画");
        sticker.image = vec![1, 2, 3];
        assert!(!sticker.is_degenerate());

        let single = Annotation::stroke(3, AnnotationKind::Eraser, vec![Point::new(1.0, 1.0)]);
        assert!(single.is_degenerate(), "擦除少于 2 点退化");
        let trail = Annotation::stroke(
            4,
            AnnotationKind::Eraser,
            vec![Point::new(1.0, 1.0), Point::new(9.0, 9.0)],
        );
        assert!(!trail.is_degenerate());
        assert_eq!(trail.bounds(), Rect::new(1.0, 1.0, 8.0, 8.0));
    }
}
