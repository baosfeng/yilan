//! 标注 → 像素级绘制指令：坐标换算、线宽/字号缩放、越界裁剪。纯逻辑，可直接单测。
//!
//! 坐标口径（契约 §3 第 5 条）：标注点是**选区本地点**；出指令时先减选区左上角、
//! 再乘缩放比，得到「裁剪位图左上原点的像素坐标」。
//!
//! 越界策略：区域图元与文字/序号按包围盒与视口求交，完全在外则不出指令；
//! 轨迹图元只看包围盒，部分可见时整条保留（光栅化阶段按像素裁剪）。

use crate::snip::annotation::{Annotation, AnnotationKind, ArrowStyle, Rgba, WatermarkAnchor};
use crate::snip::geometry::{compose_point, Point, Rect, Size};

/// 未显式设置字号时的默认值（pt）。
pub const DEFAULT_FONT_SIZE: f64 = 16.0;
/// 序号圆底半径（pt）。
pub const NUMBER_BADGE_RADIUS: f64 = 14.0;
/// 序号圆底字号 = 半径 × 该比例。
pub const NUMBER_BADGE_TEXT_RATIO: f64 = 1.1;
/// 线宽 / 字号下限（px）：再细也画 1px。
pub const MIN_STROKE_WIDTH: f64 = 1.0;
/// 虚线节拍：实段 = 线宽 × 该系数 + DASH_MIN。
pub const DASH_ON_FACTOR: f64 = 2.0;
/// 虚线节拍：空段 = 线宽 × 该系数 + DASH_MIN。
pub const DASH_OFF_FACTOR: f64 = 1.5;
/// 虚线节拍下限（px）。
pub const DASH_MIN: f64 = 2.0;
/// 聚光灯区域外压暗强度（alpha，约 0.55）。
pub const SPOTLIGHT_DIM_ALPHA: u8 = 140;
/// 水印到输出图边缘的最小留白（pt）。
pub const WATERMARK_MARGIN: f64 = 24.0;
/// 放大镜倍率：气泡内显示同中心、宽高各 1/2 的源区域。
pub const MAGNIFY_FACTOR: f64 = 2.0;
/// 二次曲线平滑每段采样步数（画笔 / 折线，与 Canvas 曲线近似）。
pub const SMOOTH_STEPS: usize = 8;

/// 一次合成的视图：选区原点、缩放比、输出位图像素尺寸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComposeView {
    /// 选区左上角（本地点）。
    pub selection_origin: Point,
    /// 捕获图像素 ÷ 屏幕点（Retina = 2.0）。
    pub scale: f64,
    /// 输出位图像素尺寸。
    pub pixel_size: Size,
}

impl ComposeView {
    /// 非有限或非正的 scale 退回 1.0（宁可 1x 也不出 NaN 坐标）。
    pub fn new(selection_origin: Point, scale: f64, pixel_size: Size) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        Self {
            selection_origin,
            scale,
            pixel_size,
        }
    }

    /// 输出位图像素矩形（左上原点）。
    pub fn viewport(&self) -> Rect {
        Rect::new(0.0, 0.0, self.pixel_size.w, self.pixel_size.h)
    }

    /// 标注本地点 → 像素点：先减选区原点，再乘 scale。
    pub fn to_pixel(&self, point: Point) -> Point {
        compose_point(point, self.selection_origin, self.scale)
    }

    /// 标注本地点矩形 → 像素矩形。
    pub fn rect_to_pixel(&self, rect: Rect) -> Rect {
        Rect::new(
            (rect.x - self.selection_origin.x) * self.scale,
            (rect.y - self.selection_origin.y) * self.scale,
            rect.w * self.scale,
            rect.h * self.scale,
        )
    }

    /// 与视口求交；完全在外返回 None。
    pub fn clip(&self, rect: Rect) -> Option<Rect> {
        rect.intersection(self.viewport())
    }

    /// 线宽缩放（px，保底 1px）。
    pub fn stroke_width(&self, line_width: f64) -> f64 {
        (line_width * self.scale).max(MIN_STROKE_WIDTH)
    }

    /// 字号缩放（px，保底 1px）；未设置时用默认 16pt。
    pub fn font_size(&self, size: Option<f64>) -> f64 {
        let base = size.unwrap_or(DEFAULT_FONT_SIZE);
        (base * self.scale).max(MIN_STROKE_WIDTH)
    }

    /// 马赛克块 / 模糊半径缩放（px，保底 1px）。
    pub fn effect(&self, value: f64) -> f64 {
        (value * self.scale).max(1.0)
    }
}

/// 一条像素级绘制指令。所有坐标都是输出位图的像素坐标。
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCmd {
    /// 实心矩形；半透明色即「高亮」（alpha 混合由平台层完成）。
    FillRect {
        rect: Rect,
        color: Rgba,
    },
    StrokeRect {
        rect: Rect,
        color: Rgba,
        width: f64,
        dashed: bool,
    },
    FillEllipse {
        rect: Rect,
        color: Rgba,
    },
    StrokeEllipse {
        rect: Rect,
        color: Rgba,
        width: f64,
        dashed: bool,
    },
    FillCircle {
        center: Point,
        radius: f64,
        color: Rgba,
    },
    /// 实心多边形（M16.3：实心箭头头部）。
    FillPolygon {
        points: Vec<Point>,
        color: Rgba,
    },
    StrokePath {
        points: Vec<Point>,
        color: Rgba,
        width: f64,
        dashed: bool,
        closed: bool,
    },
    /// 文字：`origin` 是文本框左上角，`rotation` 已归一到 0/90/180/270。
    Text {
        origin: Point,
        text: String,
        color: Rgba,
        size: f64,
        bold: bool,
        rotation: f64,
    },
    /// 序号：圆底 + 居中数字。
    NumberBadge {
        center: Point,
        radius: f64,
        number: u32,
        color: Rgba,
        text_size: f64,
    },
    /// 马赛克：区域内按 block 边长取块均值。
    Mosaic {
        rect: Rect,
        block: f64,
    },
    /// 模糊：区域内盒式模糊。
    Blur {
        rect: Rect,
        radius: f64,
    },
    /// 聚光灯：`rect` 内保持原样，外部按 `feather` 线性压暗到 `dim`。
    Spotlight {
        rect: Rect,
        feather: f64,
        dim: Rgba,
    },
    /// 水印：九宫格锚点定位的文字，实际原点由光栅化阶段的字形度量算。
    Watermark {
        anchor: WatermarkAnchor,
        text: String,
        color: Rgba,
        size: f64,
        bold: bool,
        rotation: f64,
        margin: f64,
    },
    /// 放大镜：`source` 是原始底图里同中心的源区域（像素），画进内切椭圆裁剪的 `rect`，再描边。
    Magnify {
        rect: Rect,
        source: Rect,
        border: Rgba,
        width: f64,
    },
}

/// 按 z 升序把整栈标注转成指令；退化标注与完全越界的图元直接丢弃。
pub fn plan(annotations: &[Annotation], view: ComposeView) -> Vec<DrawCmd> {
    let mut ordered: Vec<&Annotation> = annotations
        .iter()
        .filter(|annotation| !annotation.is_degenerate())
        .collect();
    ordered.sort_by_key(|annotation| annotation.z);
    ordered
        .into_iter()
        .flat_map(|annotation| plan_one(annotation, view))
        .collect()
}

/// 单条标注 → 指令序列。
pub fn plan_one(annotation: &Annotation, view: ComposeView) -> Vec<DrawCmd> {
    if annotation.is_degenerate() {
        return Vec::new();
    }
    let color = annotation.style.color;
    let width = view.stroke_width(annotation.style.line_width);
    let dashed = annotation.style.dashed;
    match annotation.kind {
        AnnotationKind::Rectangle => {
            let Some(rect) = view.clip(view.rect_to_pixel(annotation.rect())) else {
                return Vec::new();
            };
            if annotation.style.filled {
                vec![DrawCmd::FillRect { rect, color }]
            } else {
                vec![DrawCmd::StrokeRect {
                    rect,
                    color,
                    width,
                    dashed,
                }]
            }
        }
        AnnotationKind::Ellipse => {
            let Some(rect) = view.clip(view.rect_to_pixel(annotation.rect())) else {
                return Vec::new();
            };
            if annotation.style.filled {
                vec![DrawCmd::FillEllipse { rect, color }]
            } else {
                vec![DrawCmd::StrokeEllipse {
                    rect,
                    color,
                    width,
                    dashed,
                }]
            }
        }
        AnnotationKind::Line => {
            let points = vec![
                view.to_pixel(annotation.start),
                view.to_pixel(annotation.end),
            ];
            if !path_visible(&points, view) {
                return Vec::new();
            }
            vec![DrawCmd::StrokePath {
                points,
                color,
                width,
                dashed,
                closed: false,
            }]
        }
        AnnotationKind::Arrow => {
            let from = view.to_pixel(annotation.start);
            let tip = view.to_pixel(annotation.end);
            if !path_visible(&[from, tip], view) {
                return Vec::new();
            }
            let [left, right] = arrow_head(tip, from, width);
            let mut commands = vec![DrawCmd::StrokePath {
                points: vec![from, tip],
                color,
                width,
                dashed,
                closed: false,
            }];
            match annotation.style.arrow_style {
                ArrowStyle::Standard => commands.push(DrawCmd::StrokePath {
                    points: vec![left, tip, right],
                    color,
                    width,
                    dashed: false,
                    closed: false,
                }),
                ArrowStyle::Double => {
                    let [tail_left, tail_right] = arrow_head(from, tip, width);
                    commands.push(DrawCmd::StrokePath {
                        points: vec![left, tip, right],
                        color,
                        width,
                        dashed: false,
                        closed: false,
                    });
                    commands.push(DrawCmd::StrokePath {
                        points: vec![tail_left, from, tail_right],
                        color,
                        width,
                        dashed: false,
                        closed: false,
                    });
                }
                ArrowStyle::Filled => commands.push(DrawCmd::FillPolygon {
                    points: vec![tip, left, right],
                    color,
                }),
            }
            commands
        }
        AnnotationKind::Polyline | AnnotationKind::Freehand => {
            let points: Vec<Point> = annotation
                .points
                .iter()
                .map(|point| view.to_pixel(*point))
                .collect();
            let points = if annotation.style.smooth {
                smooth_path(&points, SMOOTH_STEPS)
            } else {
                points
            };
            if !path_visible(&points, view) {
                return Vec::new();
            }
            vec![DrawCmd::StrokePath {
                points,
                color,
                width,
                dashed,
                closed: false,
            }]
        }
        AnnotationKind::Text => {
            let origin = view.to_pixel(annotation.start);
            let viewport = view.viewport();
            if origin.x > viewport.max_x() || origin.y > viewport.max_y() {
                return Vec::new();
            }
            vec![DrawCmd::Text {
                origin,
                text: annotation.text.clone(),
                color,
                size: view.font_size(annotation.style.text.size),
                bold: annotation.style.text.bold,
                rotation: normalize_rotation(annotation.rotation),
            }]
        }
        AnnotationKind::Number => {
            let Ok(number) = annotation.text.trim().parse::<u32>() else {
                return Vec::new();
            };
            if number == 0 {
                return Vec::new();
            }
            let center = view.to_pixel(annotation.start);
            let radius = NUMBER_BADGE_RADIUS * view.scale;
            let bounds = Rect::new(
                center.x - radius,
                center.y - radius,
                radius * 2.0,
                radius * 2.0,
            );
            if view.clip(bounds).is_none() {
                return Vec::new();
            }
            vec![DrawCmd::NumberBadge {
                center,
                radius,
                number,
                color,
                text_size: radius * NUMBER_BADGE_TEXT_RATIO,
            }]
        }
        AnnotationKind::Mosaic => {
            let Some(rect) = view.clip(view.rect_to_pixel(annotation.rect())) else {
                return Vec::new();
            };
            vec![DrawCmd::Mosaic {
                rect,
                block: view.effect(annotation.style.effect.block),
            }]
        }
        AnnotationKind::Blur => {
            let Some(rect) = view.clip(view.rect_to_pixel(annotation.rect())) else {
                return Vec::new();
            };
            vec![DrawCmd::Blur {
                rect,
                radius: view.effect(annotation.style.effect.blur_radius),
            }]
        }
        AnnotationKind::Spotlight => {
            let Some(rect) = view.clip(view.rect_to_pixel(annotation.rect())) else {
                return Vec::new();
            };
            vec![DrawCmd::Spotlight {
                rect,
                feather: view.effect(annotation.style.feather),
                dim: Rgba::new(0, 0, 0, SPOTLIGHT_DIM_ALPHA),
            }]
        }
        AnnotationKind::Watermark => {
            let opacity = annotation.style.opacity.clamp(0.0, 1.0);
            vec![DrawCmd::Watermark {
                anchor: annotation.anchor,
                text: annotation.text.clone(),
                color: Rgba::new(color.r, color.g, color.b, (opacity * 255.0).round() as u8),
                size: view.font_size(annotation.style.text.size),
                bold: annotation.style.text.bold,
                rotation: normalize_rotation(annotation.rotation),
                margin: view.effect(WATERMARK_MARGIN),
            }]
        }
        AnnotationKind::Magnify => {
            let rect = view.rect_to_pixel(annotation.rect());
            if view.clip(rect).is_none() {
                return Vec::new();
            }
            vec![DrawCmd::Magnify {
                source: magnify_source(rect),
                rect,
                border: color,
                width,
            }]
        }
    }
}

/// 画笔平滑：按 Canvas `drawPath` 的二次曲线中点算法采样成折线。
/// 少于 3 个点保持原样（直线段）；`steps` 为每段采样数（至少 1）。
pub fn smooth_path(points: &[Point], steps: usize) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let steps = steps.max(1);
    let midpoint = |a: Point, b: Point| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let mut out = vec![points[0]];
    for index in 1..points.len() {
        let start = if index == 1 {
            points[0]
        } else {
            midpoint(points[index - 2], points[index - 1])
        };
        let control = points[index - 1];
        let end = midpoint(points[index - 1], points[index]);
        for step in 1..=steps {
            let t = step as f64 / steps as f64;
            let inverse = 1.0 - t;
            out.push(Point::new(
                inverse * inverse * start.x + 2.0 * inverse * t * control.x + t * t * end.x,
                inverse * inverse * start.y + 2.0 * inverse * t * control.y + t * t * end.y,
            ));
        }
    }
    let last = points[points.len() - 1];
    if out.last() != Some(&last) {
        out.push(last);
    }
    out
}

/// 放大镜源区域（像素）：与气泡同中心，宽高各缩为 1/`MAGNIFY_FACTOR`。
pub fn magnify_source(rect: Rect) -> Rect {
    let w = rect.w / MAGNIFY_FACTOR;
    let h = rect.h / MAGNIFY_FACTOR;
    Rect::new(
        rect.x + (rect.w - w) / 2.0,
        rect.y + (rect.h - h) / 2.0,
        w,
        h,
    )
}

/// 聚光灯的压暗覆盖率：区域内 0，区域外随 `feather` 线性升到 1（硬边时一步到 1）。
///
/// `point` 是像素坐标；`feather` 为 0 或非有限值时按硬边处理。
pub fn spotlight_alpha(rect: Rect, feather: f64, point: Point) -> f64 {
    let dx = (rect.x - point.x).max(point.x - rect.max_x()).max(0.0);
    let dy = (rect.y - point.y).max(point.y - rect.max_y()).max(0.0);
    if dx <= 0.0 && dy <= 0.0 {
        return 0.0;
    }
    if !feather.is_finite() || feather <= 0.0 {
        return 1.0;
    }
    ((dx * dx + dy * dy).sqrt() / feather).min(1.0)
}

/// 水印九宫格摆放：`viewport` 是输出图矩形（像素），`text` 是文本像素尺寸。
///
/// 边距非有限或为负按 0 处理；越界不做钳制（由光栅化阶段按位图裁剪）。
pub fn watermark_origin(anchor: WatermarkAnchor, viewport: Rect, text: Size, margin: f64) -> Point {
    let margin = if margin.is_finite() {
        margin.max(0.0)
    } else {
        0.0
    };
    let x = match anchor.column() {
        0 => viewport.x + margin,
        1 => viewport.x + (viewport.w - text.w) / 2.0,
        _ => viewport.max_x() - margin - text.w,
    };
    let y = match anchor.row() {
        0 => viewport.y + margin,
        1 => viewport.y + (viewport.h - text.h) / 2.0,
        _ => viewport.max_y() - margin - text.h,
    };
    Point::new(x, y)
}

/// 箭头两翼端点（像素坐标）：头长随线宽放大，最短 10px，张角约 48°。
pub fn arrow_head(tip: Point, from: Point, width: f64) -> [Point; 2] {
    let length = (width * 4.0).max(10.0);
    let dx = tip.x - from.x;
    let dy = tip.y - from.y;
    let norm = (dx * dx + dy * dy).sqrt();
    if norm <= f64::EPSILON {
        return [tip, tip];
    }
    let (ux, uy) = (dx / norm, dy / norm);
    let (px, py) = (-uy, ux);
    let base = Point::new(tip.x - ux * length, tip.y - uy * length);
    let half = length * 0.45;
    [
        Point::new(base.x + px * half, base.y + py * half),
        Point::new(base.x - px * half, base.y - py * half),
    ]
}

/// 旋转角归一到 0/90/180/270（非有限值按 0 处理）。
pub fn normalize_rotation(degrees: f64) -> f64 {
    if !degrees.is_finite() {
        return 0.0;
    }
    ((degrees / 90.0).round() * 90.0).rem_euclid(360.0)
}

fn path_bounds(points: &[Point]) -> Option<Rect> {
    let first = points.first()?;
    let (mut min_x, mut min_y) = (first.x, first.y);
    let (mut max_x, mut max_y) = (first.x, first.y);
    for point in points {
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }
    Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
}

/// 轨迹包围盒按 1px 外扩后再求交：水平/竖直线段的包围盒高度或宽度为 0，
/// 不求交会被 [`Rect::intersection`] 当成空矩形误杀。
fn path_visible(points: &[Point], view: ComposeView) -> bool {
    path_bounds(points)
        .map(|bounds| {
            Rect::new(
                bounds.x - 1.0,
                bounds.y - 1.0,
                bounds.w + 2.0,
                bounds.h + 2.0,
            )
        })
        .and_then(|bounds| view.clip(bounds))
        .is_some()
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
