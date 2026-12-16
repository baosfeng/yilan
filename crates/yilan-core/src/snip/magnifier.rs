//! 放大镜与取色：120pt 方块 / 8× / 15pt 采样跨度、贴边翻转、像素采样与色值格式化。
//!
//! 采样源是**已抓取的底图**（整屏 PNG），不实时截屏；底图是像素单位，
//! 采样前先按 scale（像素 ÷ 点）换算，再 floor 到像素下标（契约 §3 第 3 条）。
//! 坐标一律本屏本地点（左上原点）。

use crate::snip::annotation::Rgba;
use crate::snip::geometry::{point_to_pixel, Point, Rect, Size};

/// 放大镜方块边长（pt）。
pub const MAGNIFIER_SIZE: f64 = 120.0;
/// 放大倍数。
pub const MAGNIFIER_ZOOM: f64 = 8.0;
/// 采样跨度（pt）= 方块边长 ÷ 放大倍数。
pub const MAGNIFIER_SPAN: f64 = MAGNIFIER_SIZE / MAGNIFIER_ZOOM;
/// 放大镜与光标的间距（pt）。
pub const MAGNIFIER_GAP: f64 = 18.0;
/// 文案区高度（pt）：坐标一行 + 色值一行。
pub const MAGNIFIER_READOUT_HEIGHT: f64 = 44.0;
/// 屏幕边缘安全距离（pt）。
pub const MAGNIFIER_MARGIN: f64 = 8.0;

/// 放大镜摆放：源区域（本地点）、方块、方块内十字位置、文案区。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnifierPlan {
    /// 底图上的采样源区域（本地点，已夹在屏内）。
    pub source: Rect,
    /// 放大镜方块（本地点）。
    pub dest: Rect,
    /// 光标在方块内的位置（pt）。
    pub crosshair: Point,
    /// 坐标 + 色值文案区。
    pub readout: Rect,
    /// 文案在方块上方（贴底边时翻转）。
    pub readout_above: bool,
}

/// 规划放大镜：光标旁优先右下，贴边时翻到左上；采样区夹在屏内并同步十字位置。
pub fn plan(cursor: Point, viewport: Size, size: f64, zoom: f64, gap: f64) -> MagnifierPlan {
    let size = if size.is_finite() && size > 0.0 {
        size
    } else {
        MAGNIFIER_SIZE
    };
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let gap = if gap.is_finite() && gap >= 0.0 {
        gap
    } else {
        MAGNIFIER_GAP
    };
    let view_w = viewport.w.max(1.0);
    let view_h = viewport.h.max(1.0);

    // 采样跨度不超屏；源区域尽量以光标为中心，贴边时夹回屏内。
    let span_w = (size / zoom).min(view_w);
    let span_h = (size / zoom).min(view_h);
    let source_x = (cursor.x - span_w / 2.0).clamp(0.0, (view_w - span_w).max(0.0));
    let source_y = (cursor.y - span_h / 2.0).clamp(0.0, (view_h - span_h).max(0.0));
    let source = Rect::new(source_x, source_y, span_w, span_h);

    // 方块优先放光标右下，右边放不下翻到左侧，下面放不下翻到上方。
    let readout_need = size + 4.0 + MAGNIFIER_READOUT_HEIGHT;
    let max_x = (view_w - size - MAGNIFIER_MARGIN).max(MAGNIFIER_MARGIN);
    let mut dest_x = cursor.x + gap;
    if dest_x + size > view_w - MAGNIFIER_MARGIN {
        dest_x = cursor.x - gap - size;
    }
    dest_x = dest_x.clamp(MAGNIFIER_MARGIN, max_x);
    let mut readout_above = cursor.y + gap + readout_need + MAGNIFIER_MARGIN > view_h;
    let readout_min_y = MAGNIFIER_MARGIN + MAGNIFIER_READOUT_HEIGHT + 4.0;
    // 上方也放不下（光标贴顶）就仍放下方，由夹取兜底。
    if readout_above && cursor.y - gap - size < readout_min_y {
        readout_above = false;
    }
    let dest_y = if readout_above {
        let max_y = (view_h - size - MAGNIFIER_MARGIN).max(readout_min_y);
        (cursor.y - gap - size).clamp(readout_min_y, max_y)
    } else {
        let max_y = (view_h - readout_need - MAGNIFIER_MARGIN).max(MAGNIFIER_MARGIN);
        (cursor.y + gap).clamp(MAGNIFIER_MARGIN, max_y)
    };
    let dest = Rect::new(dest_x, dest_y, size, size);

    // 有效放大倍数按实际采样跨度算（小屏时 span 被压过）。
    let scale_x = if source.w > 0.0 {
        size / source.w
    } else {
        zoom
    };
    let scale_y = if source.h > 0.0 {
        size / source.h
    } else {
        zoom
    };
    let crosshair = Point::new(
        (cursor.x - source.x) * scale_x,
        (cursor.y - source.y) * scale_y,
    );

    let readout_y = if readout_above {
        dest.y - MAGNIFIER_READOUT_HEIGHT - 4.0
    } else {
        dest.y + size + 4.0
    };
    let readout = Rect::new(dest.x, readout_y, size, MAGNIFIER_READOUT_HEIGHT);

    MagnifierPlan {
        source,
        dest,
        crosshair,
        readout,
        readout_above,
    }
}

/// 像素坐标（可为小数）→ 采样下标：floor 后夹到图内；图尺寸为 0 返回 None。
pub fn pixel_index(width: usize, height: usize, point: Point) -> Option<(usize, usize)> {
    if width == 0 || height == 0 || !point.x.is_finite() || !point.y.is_finite() {
        return None;
    }
    let x = point.x.floor();
    let y = point.y.floor();
    if x < 0.0 || y < 0.0 || x >= width as f64 || y >= height as f64 {
        return None;
    }
    Some((x as usize, y as usize))
}

/// 从 RGBA8 像素缓冲采样一个像素（point 为像素坐标）。
pub fn sample_rgba(pixels: &[u8], width: usize, height: usize, point: Point) -> Option<Rgba> {
    let (x, y) = pixel_index(width, height, point)?;
    let index = (y * width + x) * 4;
    let chunk = pixels.get(index..index + 4)?;
    Some(Rgba::new(chunk[0], chunk[1], chunk[2], chunk[3]))
}

/// 屏幕本地点 → 像素坐标，再采样（scale = 底图像素 ÷ 屏幕点）。
pub fn sample_at_point(
    pixels: &[u8],
    width: usize,
    height: usize,
    point: Point,
    scale: f64,
) -> Option<Rgba> {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    sample_rgba(pixels, width, height, point_to_pixel(point, scale))
}

/// #RRGGBB（取色面板固定六位，alpha 不参与显示）。
pub fn format_hex(color: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

/// rgb(r, g, b)（Shift 切换用）。
pub fn format_rgb(color: Rgba) -> String {
    format!("rgb({}, {}, {})", color.r, color.g, color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Size {
        Size::new(1512.0, 982.0)
    }

    #[test]
    fn plan_centers_source_and_places_right_below() {
        let plan = plan(
            Point::new(400.0, 300.0),
            viewport(),
            MAGNIFIER_SIZE,
            MAGNIFIER_ZOOM,
            MAGNIFIER_GAP,
        );
        assert_eq!(
            plan.source,
            Rect::new(392.5, 292.5, MAGNIFIER_SPAN, MAGNIFIER_SPAN)
        );
        assert_eq!(
            plan.dest,
            Rect::new(418.0, 318.0, MAGNIFIER_SIZE, MAGNIFIER_SIZE)
        );
        assert_eq!(plan.crosshair, Point::new(60.0, 60.0));
        assert!(!plan.readout_above);
        assert_eq!(plan.readout.y, plan.dest.max_y() + 4.0);
    }

    #[test]
    fn plan_flips_left_near_right_edge() {
        let plan = plan(
            Point::new(1500.0, 400.0),
            viewport(),
            MAGNIFIER_SIZE,
            MAGNIFIER_ZOOM,
            MAGNIFIER_GAP,
        );
        // 右侧放不下（1500+18+120 > 1504），翻到左侧
        assert_eq!(plan.dest.x, 1500.0 - 18.0 - 120.0);
        assert_eq!(plan.source.x, 1492.5);
        assert_eq!(plan.crosshair.x, (1500.0 - plan.source.x) * 8.0);
    }

    #[test]
    fn plan_flips_readout_above_near_bottom_edge() {
        let plan = plan(
            Point::new(700.0, 970.0),
            viewport(),
            MAGNIFIER_SIZE,
            MAGNIFIER_ZOOM,
            MAGNIFIER_GAP,
        );
        assert!(plan.readout_above);
        assert_eq!(plan.dest.y + MAGNIFIER_SIZE, 970.0 - 18.0);
        assert_eq!(plan.readout.max_y(), plan.dest.y - 4.0);
    }

    #[test]
    fn plan_keeps_crosshair_on_screen_edges() {
        let plan = plan(
            Point::new(2.0, 2.0),
            viewport(),
            MAGNIFIER_SIZE,
            MAGNIFIER_ZOOM,
            MAGNIFIER_GAP,
        );
        assert_eq!(plan.source.x, 0.0);
        assert!((plan.crosshair.x - 16.0).abs() < 1e-9);
        assert!((plan.crosshair.y - 16.0).abs() < 1e-9);
    }

    #[test]
    fn sample_one_pixel_checkerboard() {
        // 4×4 1px 棋盘格：x+y 为偶数 = 红，奇数 = 蓝。
        let width = 4usize;
        let height = 4usize;
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                if (x + y) % 2 == 0 {
                    pixels.extend_from_slice(&[255, 0, 0, 255]);
                } else {
                    pixels.extend_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        for y in 0..height {
            for x in 0..width {
                let expected = if (x + y) % 2 == 0 {
                    Rgba::new(255, 0, 0, 255)
                } else {
                    Rgba::new(0, 0, 255, 255)
                };
                assert_eq!(
                    sample_rgba(&pixels, width, height, Point::new(x as f64, y as f64)),
                    Some(expected),
                    "({x}, {y})"
                );
            }
        }
        // 越界不采样
        assert_eq!(
            sample_rgba(&pixels, width, height, Point::new(4.0, 0.0)),
            None
        );
        assert_eq!(
            sample_rgba(&pixels, width, height, Point::new(-1.0, 0.0)),
            None
        );
        assert_eq!(sample_rgba(&pixels, 0, 0, Point::new(0.0, 0.0)), None);
    }

    #[test]
    fn sample_uses_floor_and_scale() {
        let pixels = vec![
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
        ];
        // 2×2 图，scale=2：本地点 (0.6, 0.6) → 像素 (1.2, 1.2) → 下标 (1, 1)
        assert_eq!(
            sample_at_point(&pixels, 2, 2, Point::new(0.6, 0.6), 2.0),
            Some(Rgba::new(100, 110, 120, 255))
        );
        // 1x：本地点 (0.99, 0.99) → 下标 (0, 0)
        assert_eq!(
            sample_at_point(&pixels, 2, 2, Point::new(0.99, 0.99), 1.0),
            Some(Rgba::new(10, 20, 30, 255))
        );
        // 越界按屏外处理
        assert_eq!(
            sample_at_point(&pixels, 2, 2, Point::new(2.0, 0.0), 1.0),
            None
        );
    }

    #[test]
    fn formats_hex_and_rgb_without_alpha() {
        let color = Rgba::new(18, 179, 76, 255);
        assert_eq!(format_hex(color), "#12B34C");
        assert_eq!(format_rgb(color), "rgb(18, 179, 76)");
        // alpha 不参与取色文案
        assert_eq!(format_hex(Rgba::new(0, 0, 0, 0)), "#000000");
        assert_eq!(format_hex(Rgba::new(255, 255, 255, 128)), "#FFFFFF");
    }
}
