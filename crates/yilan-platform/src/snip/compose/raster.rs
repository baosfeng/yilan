//! 光栅化原语：填充、描边（含虚线）、马赛克、模糊。
//!
//! 全部按像素中心采样，alpha 走 source-over；坐标越界自动夹到图内。

use yilan_core::snip::annotation::{Rgba, WatermarkAnchor};
use yilan_core::snip::geometry::{Point, Rect, Size};
use yilan_core::snip::render::{self, DrawCmd};

use super::text;
use super::{Bitmap, MAX_BLUR_RADIUS};

pub(super) fn apply(bitmap: &mut Bitmap, commands: &[DrawCmd], source: &Bitmap) {
    for command in commands {
        apply_one(bitmap, command, source);
    }
}

fn apply_one(bitmap: &mut Bitmap, command: &DrawCmd, source: &Bitmap) {
    match command {
        DrawCmd::FillRect { rect, color } => bitmap.fill_rect(*rect, *color),
        DrawCmd::StrokeRect {
            rect,
            color,
            width,
            dashed,
        } => {
            let corners = [
                Point::new(rect.x, rect.y),
                Point::new(rect.max_x(), rect.y),
                Point::new(rect.max_x(), rect.max_y()),
                Point::new(rect.x, rect.max_y()),
            ];
            bitmap.stroke_path(&corners, *color, *width, *dashed, true);
        }
        DrawCmd::FillEllipse { rect, color } => bitmap.fill_ellipse(*rect, *color),
        DrawCmd::StrokeEllipse {
            rect,
            color,
            width,
            dashed,
        } => {
            let outline = ellipse_outline(*rect);
            bitmap.stroke_path(&outline, *color, *width, *dashed, true);
        }
        DrawCmd::FillCircle {
            center,
            radius,
            color,
        } => bitmap.fill_ellipse(circle_rect(*center, *radius), *color),
        DrawCmd::FillPolygon { points, color } => bitmap.fill_polygon(points, *color),
        DrawCmd::StrokePath {
            points,
            color,
            width,
            dashed,
            closed,
        } => bitmap.stroke_path(points, *color, *width, *dashed, *closed),
        DrawCmd::Text {
            origin,
            text: content,
            color,
            size,
            bold,
            rotation,
        } => bitmap.text(*origin, content, *color, *size, *bold, *rotation),
        DrawCmd::NumberBadge {
            center,
            radius,
            number,
            color,
            text_size,
        } => {
            bitmap.fill_ellipse(circle_rect(*center, *radius), *color);
            let digits = number.to_string();
            let (width, height) = text::measure(&digits, *text_size);
            let origin = Point::new(center.x - width / 2.0, center.y - height / 2.0);
            bitmap.text(
                origin,
                &digits,
                Rgba::new(255, 255, 255, 255),
                *text_size,
                true,
                0.0,
            );
        }
        DrawCmd::Mosaic { rect, block } => bitmap.mosaic(*rect, *block),
        DrawCmd::Blur { rect, radius } => bitmap.blur(*rect, *radius),
        DrawCmd::Spotlight { rect, feather, dim } => bitmap.spotlight(*rect, *feather, *dim),
        DrawCmd::Watermark {
            anchor,
            text: content,
            color,
            size,
            bold,
            rotation,
            margin,
        } => bitmap.watermark(WatermarkSpec {
            anchor: *anchor,
            content,
            color: *color,
            size: *size,
            bold: *bold,
            rotation: *rotation,
            margin: *margin,
        }),
        DrawCmd::Magnify {
            rect,
            source: source_rect,
            border,
            width,
        } => bitmap.magnify(*rect, source, *source_rect, *border, *width),
        DrawCmd::SpeechBubble {
            rect,
            tail,
            radius,
            padding,
            fill,
            border,
            width,
            text: content,
            text_size,
            bold,
        } => bitmap.speech_bubble(BubbleSpec {
            rect: *rect,
            tail: *tail,
            radius: *radius,
            padding: *padding,
            fill: *fill,
            border: *border,
            width: *width,
            content,
            text_size: *text_size,
            bold: *bold,
        }),
        DrawCmd::Sticker { rect, data } => bitmap.sticker(*rect, data),
    }
}

/// 水印绘制参数（字段多，打包传入以免参数列表过长）。
struct WatermarkSpec<'a> {
    anchor: WatermarkAnchor,
    content: &'a str,
    color: Rgba,
    size: f64,
    bold: bool,
    rotation: f64,
    margin: f64,
}

/// 气泡绘制参数（字段多，打包传入）。
struct BubbleSpec<'a> {
    rect: Rect,
    tail: [Point; 3],
    radius: f64,
    padding: f64,
    fill: Rgba,
    border: Rgba,
    width: f64,
    content: &'a str,
    text_size: f64,
    bold: bool,
}

impl Bitmap {
    /// 像素坐标的写入范围（半开区间），完全在外返回 None。
    pub(super) fn bounds(&self, rect: Rect) -> Option<(u32, u32, u32, u32)> {
        let x0 = rect.min_x().floor().max(0.0);
        let y0 = rect.min_y().floor().max(0.0);
        let x1 = rect.max_x().ceil().min(self.width as f64);
        let y1 = rect.max_y().ceil().min(self.height as f64);
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some((x0 as u32, y0 as u32, x1 as u32, y1 as u32))
        }
    }

    /// source-over 混合；alpha=255 直接覆盖。
    pub(super) fn blend(&mut self, x: u32, y: u32, color: Rgba) {
        if x >= self.width || y >= self.height || color.a == 0 {
            return;
        }
        let index = ((y * self.width + x) * 4) as usize;
        if color.a == 255 {
            self.rgba[index..index + 4].copy_from_slice(&[color.r, color.g, color.b, 255]);
            return;
        }
        let source_alpha = color.a as u32;
        let destination_alpha = self.rgba[index + 3] as u32;
        let out_alpha = source_alpha + destination_alpha * (255 - source_alpha) / 255;
        if out_alpha == 0 {
            return;
        }
        let source_weight = source_alpha * 255;
        let destination_weight = destination_alpha * (255 - source_alpha);
        let channels = [color.r, color.g, color.b];
        for (offset, source) in channels.into_iter().enumerate() {
            let destination = self.rgba[index + offset] as u32;
            let value = (source as u32 * source_weight + destination * destination_weight)
                / (out_alpha * 255);
            self.rgba[index + offset] = value.min(255) as u8;
        }
        self.rgba[index + 3] = out_alpha.min(255) as u8;
    }

    pub(super) fn fill_rect(&mut self, rect: Rect, color: Rgba) {
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, color);
            }
        }
    }

    fn fill_ellipse(&mut self, rect: Rect, color: Rgba) {
        let (rx, ry) = (rect.w / 2.0, rect.h / 2.0);
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let center = Point::new(rect.x + rx, rect.y + ry);
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return;
        };
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - center.y) / ry;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - center.x) / rx;
                if dx * dx + dy * dy <= 1.0 {
                    self.blend(x, y, color);
                }
            }
        }
    }

    /// 实心多边形（奇偶规则，按像素中心判定；用于实心箭头头部）。
    fn fill_polygon(&mut self, points: &[Point], color: Rgba) {
        if points.len() < 3 {
            return;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (points[0].x, points[0].y, points[0].x, points[0].y);
        for point in points {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
        let Some((x0, y0, x1, y1)) =
            self.bounds(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
        else {
            return;
        };
        for y in y0..y1 {
            let py = y as f64 + 0.5;
            for x in x0..x1 {
                let px = x as f64 + 0.5;
                let mut inside = false;
                let mut previous = points.len() - 1;
                for current in 0..points.len() {
                    let (xi, yi) = (points[current].x, points[current].y);
                    let (xj, yj) = (points[previous].x, points[previous].y);
                    if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    previous = current;
                }
                if inside {
                    self.blend(x, y, color);
                }
            }
        }
    }

    /// 折线描边：按线宽画圆头笔画；虚线按路径累计长度切段。
    fn stroke_path(
        &mut self,
        points: &[Point],
        color: Rgba,
        width: f64,
        dashed: bool,
        closed: bool,
    ) {
        if points.is_empty() {
            return;
        }
        let radius = (width / 2.0).max(0.5);
        let on = (width * render::DASH_ON_FACTOR + render::DASH_MIN).max(1.0);
        let off = (width * render::DASH_OFF_FACTOR + render::DASH_MIN).max(1.0);
        let period = on + off;
        let mut segments: Vec<(Point, Point)> =
            points.windows(2).map(|pair| (pair[0], pair[1])).collect();
        if closed {
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                segments.push((*last, *first));
            }
        }
        let mut phase = 0.0_f64;
        for (from, to) in segments {
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let length = (dx * dx + dy * dy).sqrt();
            if length <= f64::EPSILON {
                continue;
            }
            if !dashed {
                self.stroke_segment(from, to, color, radius);
                continue;
            }
            let (ux, uy) = (dx / length, dy / length);
            let mut offset = 0.0;
            while offset < length {
                let within = phase.rem_euclid(period);
                let (drawing, remaining) = if within < on {
                    (true, on - within)
                } else {
                    (false, period - within)
                };
                let step = remaining.min(length - offset);
                if step <= 0.0 {
                    break;
                }
                if drawing {
                    let start = Point::new(from.x + ux * offset, from.y + uy * offset);
                    let end =
                        Point::new(from.x + ux * (offset + step), from.y + uy * (offset + step));
                    self.stroke_segment(start, end, color, radius);
                }
                offset += step;
                phase = (phase + step).rem_euclid(period);
            }
        }
    }

    /// 单段笔画：按到线段的距离做 1px 抗锯齿。
    fn stroke_segment(&mut self, from: Point, to: Point, color: Rgba, radius: f64) {
        let min_x = from.x.min(to.x) - radius - 1.0;
        let min_y = from.y.min(to.y) - radius - 1.0;
        let max_x = from.x.max(to.x) + radius + 1.0;
        let max_y = from.y.max(to.y) + radius + 1.0;
        let Some((x0, y0, x1, y1)) =
            self.bounds(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
        else {
            return;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let point = Point::new(x as f64 + 0.5, y as f64 + 0.5);
                let distance = distance_to_segment(point, from, to);
                let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    let mut shaded = color;
                    shaded.a = (color.a as f64 * coverage).round().clamp(0.0, 255.0) as u8;
                    self.blend(x, y, shaded);
                }
            }
        }
    }

    /// 马赛克：块内取均值后整块填充。
    fn mosaic(&mut self, rect: Rect, block: f64) {
        let block = block.round().max(1.0) as u32;
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return;
        };
        let mut block_y = y0;
        while block_y < y1 {
            let block_bottom = (block_y + block).min(y1);
            let mut block_x = x0;
            while block_x < x1 {
                let block_right = (block_x + block).min(x1);
                let mut sum = [0u64; 4];
                let mut count = 0u64;
                for y in block_y..block_bottom {
                    for x in block_x..block_right {
                        let index = ((y * self.width + x) * 4) as usize;
                        for (channel, value) in self.rgba[index..index + 4].iter().enumerate() {
                            sum[channel] += *value as u64;
                        }
                        count += 1;
                    }
                }
                let count = count.max(1);
                let average = [
                    (sum[0] / count) as u8,
                    (sum[1] / count) as u8,
                    (sum[2] / count) as u8,
                    (sum[3] / count) as u8,
                ];
                for y in block_y..block_bottom {
                    for x in block_x..block_right {
                        let index = ((y * self.width + x) * 4) as usize;
                        self.rgba[index..index + 4].copy_from_slice(&average);
                    }
                }
                block_x = block_right;
            }
            block_y = block_bottom;
        }
    }

    /// 聚光灯：区域外整幅压暗，靠近区域的 `feather` 带内线性过渡；
    /// 覆盖率取自 core 的纯函数（与预览口径一致）。
    fn spotlight(&mut self, rect: Rect, feather: f64, dim: Rgba) {
        let feather = if feather.is_finite() {
            feather.max(0.0)
        } else {
            0.0
        };
        let full = Rect::new(0.0, 0.0, self.width as f64, self.height as f64);
        let Some((x0, y0, x1, y1)) = self.bounds(full) else {
            return;
        };
        for y in y0..y1 {
            let row_outside = y as f64 + 1.0 <= rect.y || y as f64 >= rect.max_y();
            let row_far =
                y as f64 + 0.5 < rect.y - feather || y as f64 + 0.5 > rect.max_y() + feather;
            if row_outside && row_far {
                // 整行都远离选区：等值满压暗，不必逐像素算距离。
                for x in x0..x1 {
                    self.blend(x, y, dim);
                }
                continue;
            }
            for x in x0..x1 {
                let point = Point::new(x as f64 + 0.5, y as f64 + 0.5);
                let coverage = render::spotlight_alpha(rect, feather, point);
                if coverage <= 0.0 {
                    continue;
                }
                let mut shaded = dim;
                shaded.a = (dim.a as f64 * coverage).round().clamp(0.0, 255.0) as u8;
                self.blend(x, y, shaded);
            }
        }
    }

    /// 水印：九宫格锚点 + 与文字相同的点阵度量，保证烧入位置与字号自洽。
    fn watermark(&mut self, spec: WatermarkSpec<'_>) {
        let (width, height) = text::measure(spec.content, spec.size);
        let viewport = Rect::new(0.0, 0.0, self.width as f64, self.height as f64);
        let origin =
            render::watermark_origin(spec.anchor, viewport, Size::new(width, height), spec.margin);
        self.text(
            origin,
            spec.content,
            spec.color,
            spec.size,
            spec.bold,
            spec.rotation,
        );
    }

    /// 放大镜：内切椭圆内把 `origin` 的 `source_rect` 放大填满（最近邻采样，越界夹边），
    /// 再沿椭圆描边。源图是未加标注的底图，故先画标注后画放大镜也取自原始像素。
    fn magnify(
        &mut self,
        rect: Rect,
        origin: &Bitmap,
        source_rect: Rect,
        border: Rgba,
        width: f64,
    ) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let rx = rect.w / 2.0;
        let ry = rect.h / 2.0;
        let center = Point::new(rect.x + rx, rect.y + ry);
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return;
        };
        let max_x = origin.width.saturating_sub(1) as f64;
        let max_y = origin.height.saturating_sub(1) as f64;
        for y in y0..y1 {
            let dy = (y as f64 + 0.5 - center.y) / ry;
            for x in x0..x1 {
                let dx = (x as f64 + 0.5 - center.x) / rx;
                if dx * dx + dy * dy > 1.0 {
                    continue;
                }
                let u = (x as f64 + 0.5 - rect.x) / rect.w;
                let v = (y as f64 + 0.5 - rect.y) / rect.h;
                let sx = (source_rect.x + u * source_rect.w)
                    .floor()
                    .clamp(0.0, max_x) as u32;
                let sy = (source_rect.y + v * source_rect.h)
                    .floor()
                    .clamp(0.0, max_y) as u32;
                if let Some(color) = origin.pixel(sx, sy) {
                    self.blend(x, y, color);
                }
            }
        }
        let outline = ellipse_outline(rect);
        self.stroke_path(&outline, border, width, false, true);
    }

    /// 气泡：圆角矩形主体 + 左下尾巴 + 自动换行居中文字。
    ///
    /// 画序与 Canvas 一致：主体填充 → 主体描边 → 尾巴填充（盖住根部描边）→ 尾巴两腰描边。
    fn speech_bubble(&mut self, spec: BubbleSpec<'_>) {
        let radius = if spec.radius.is_finite() {
            spec.radius.clamp(0.0, spec.rect.w.min(spec.rect.h) / 2.0)
        } else {
            0.0
        };
        let outline = render::rounded_rect_points(spec.rect, radius);
        self.fill_polygon(&outline, spec.fill);
        self.stroke_path(&outline, spec.border, spec.width, false, true);
        self.fill_polygon(&spec.tail, spec.fill);
        self.stroke_path(&spec.tail, spec.border, spec.width, false, false);
        let max_width = (spec.rect.w - spec.padding * 2.0).max(1.0);
        let lines = text::wrap_lines(spec.content, spec.text_size, max_width);
        let line_height = spec.text_size * render::BUBBLE_LINE_HEIGHT;
        let total_height = line_height * lines.len() as f64;
        let mut top = spec.rect.y + (spec.rect.h - total_height) / 2.0;
        for line in lines {
            let (line_width, _) = text::measure(&line, spec.text_size);
            let origin = Point::new(spec.rect.x + (spec.rect.w - line_width) / 2.0, top);
            self.text(origin, &line, spec.border, spec.text_size, spec.bold, 0.0);
            top += line_height;
        }
    }

    /// 贴纸：解码原始 PNG/JPEG，按目标矩形最近邻缩放并 source-over 混合。
    /// 空数据 / 超限 / 解码失败静默跳过（不崩、不改其它图元）。
    fn sticker(&mut self, rect: Rect, data: &[u8]) {
        if rect.w <= 0.0
            || rect.h <= 0.0
            || data.is_empty()
            || data.len() > render::MAX_STICKER_BYTES
        {
            return;
        }
        let Ok(decoded) = image::load_from_memory(data) else {
            return;
        };
        let source = decoded.to_rgba8();
        let (source_width, source_height) = source.dimensions();
        if source_width == 0
            || source_height == 0
            || source_width > render::MAX_STICKER_SIDE
            || source_height > render::MAX_STICKER_SIDE
        {
            return;
        }
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return;
        };
        let max_x = source_width - 1;
        let max_y = source_height - 1;
        let pixels = source.as_raw();
        for y in y0..y1 {
            let v = (y as f64 + 0.5 - rect.y) / rect.h;
            let sy = ((v * source_height as f64).floor() as i64).clamp(0, max_y as i64) as u32;
            for x in x0..x1 {
                let u = (x as f64 + 0.5 - rect.x) / rect.w;
                let sx = ((u * source_width as f64).floor() as i64).clamp(0, max_x as i64) as u32;
                let index = ((sy * source_width + sx) * 4) as usize;
                self.blend(
                    x,
                    y,
                    Rgba::new(
                        pixels[index],
                        pixels[index + 1],
                        pixels[index + 2],
                        pixels[index + 3],
                    ),
                );
            }
        }
    }

    /// 模糊：区域内两轮盒式模糊（横 + 纵），窗口在区域内夹边。
    fn blur(&mut self, rect: Rect, radius: f64) {
        let radius = radius.round().clamp(1.0, MAX_BLUR_RADIUS) as usize;
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return;
        };
        let width = (x1 - x0) as usize;
        let height = (y1 - y0) as usize;
        if width < 2 || height < 2 {
            return;
        }
        let mut pixels = vec![[0.0f32; 4]; width * height];
        for (row, y) in (y0..y1).enumerate() {
            for (column, x) in (x0..x1).enumerate() {
                let index = ((y * self.width + x) * 4) as usize;
                pixels[row * width + column] = [
                    self.rgba[index] as f32,
                    self.rgba[index + 1] as f32,
                    self.rgba[index + 2] as f32,
                    self.rgba[index + 3] as f32,
                ];
            }
        }
        let mut scratch = vec![[0.0f32; 4]; width * height];
        for _ in 0..2 {
            box_blur_horizontal(&pixels, &mut scratch, width, height, radius);
            box_blur_vertical(&scratch, &mut pixels, width, height, radius);
        }
        for (row, y) in (y0..y1).enumerate() {
            for (column, x) in (x0..x1).enumerate() {
                let index = ((y * self.width + x) * 4) as usize;
                let pixel = pixels[row * width + column];
                for (channel, value) in pixel.iter().enumerate() {
                    self.rgba[index + channel] = value.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn circle_rect(center: Point, radius: f64) -> Rect {
    Rect::new(
        center.x - radius,
        center.y - radius,
        radius * 2.0,
        radius * 2.0,
    )
}

fn ellipse_outline(rect: Rect) -> Vec<Point> {
    let (rx, ry) = (rect.w / 2.0, rect.h / 2.0);
    if rx <= 0.0 || ry <= 0.0 {
        return Vec::new();
    }
    let center = Point::new(rect.x + rx, rect.y + ry);
    let perimeter =
        std::f64::consts::PI * (3.0 * (rx + ry) - ((3.0 * rx + ry) * (rx + 3.0 * ry)).sqrt());
    let steps = (perimeter.ceil() as usize).clamp(24, 4096);
    (0..=steps)
        .map(|index| {
            let angle = index as f64 / steps as f64 * std::f64::consts::TAU;
            Point::new(center.x + rx * angle.cos(), center.y + ry * angle.sin())
        })
        .collect()
}

fn distance_to_segment(point: Point, from: Point, to: Point) -> f64 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f64::EPSILON {
        return point.distance(from);
    }
    let t = (((point.x - from.x) * dx + (point.y - from.y) * dy) / length_squared).clamp(0.0, 1.0);
    point.distance(Point::new(from.x + t * dx, from.y + t * dy))
}

fn box_blur_horizontal(
    source: &[[f32; 4]],
    destination: &mut [[f32; 4]],
    width: usize,
    height: usize,
    radius: usize,
) {
    for y in 0..height {
        for x in 0..width {
            let start = x.saturating_sub(radius);
            let end = (x + radius).min(width - 1);
            let mut sum = [0.0f32; 4];
            for sample in start..=end {
                let pixel = source[y * width + sample];
                for (total, value) in sum.iter_mut().zip(pixel.iter()) {
                    *total += *value;
                }
            }
            let count = (end - start + 1) as f32;
            for total in &mut sum {
                *total /= count;
            }
            destination[y * width + x] = sum;
        }
    }
}

fn box_blur_vertical(
    source: &[[f32; 4]],
    destination: &mut [[f32; 4]],
    width: usize,
    height: usize,
    radius: usize,
) {
    for y in 0..height {
        let start = y.saturating_sub(radius);
        let end = (y + radius).min(height - 1);
        for x in 0..width {
            let mut sum = [0.0f32; 4];
            for sample in start..=end {
                let pixel = source[y * width + sample];
                for (total, value) in sum.iter_mut().zip(pixel.iter()) {
                    *total += *value;
                }
            }
            let count = (end - start + 1) as f32;
            for total in &mut sum {
                *total /= count;
            }
            destination[y * width + x] = sum;
        }
    }
}
