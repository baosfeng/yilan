//! 输出增强（M11.5）：背景留白 / 圆角 / 阴影预设的纯几何与 RGBA 合成。
//!
//! 口径：像素量 = 1x 设计值 × scale（抓屏像素 ÷ 点），scale < 1 按 1；
//! `none` 为默认且必须与输入逐字节一致（调用方直接透传，不重编码）。

use crate::snip::annotation::Rgba;

/// 预设枚举；slug 用于设置 / IPC / 历史记录（冻结）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputPreset {
    None,
    Padding,
    Rounded,
    Shadow,
    Card,
}

impl OutputPreset {
    pub const ALL: [OutputPreset; 5] = [
        OutputPreset::None,
        OutputPreset::Padding,
        OutputPreset::Rounded,
        OutputPreset::Shadow,
        OutputPreset::Card,
    ];
    pub const SLUGS: [&'static str; 5] = ["none", "padding", "rounded", "shadow", "card"];

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "none" => Some(OutputPreset::None),
            "padding" => Some(OutputPreset::Padding),
            "rounded" => Some(OutputPreset::Rounded),
            "shadow" => Some(OutputPreset::Shadow),
            "card" => Some(OutputPreset::Card),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            OutputPreset::None => "none",
            OutputPreset::Padding => "padding",
            OutputPreset::Rounded => "rounded",
            OutputPreset::Shadow => "shadow",
            OutputPreset::Card => "card",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OutputPreset::None => "无",
            OutputPreset::Padding => "留白",
            OutputPreset::Rounded => "圆角留白",
            OutputPreset::Shadow => "阴影留白",
            OutputPreset::Card => "圆角阴影卡片",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            OutputPreset::None => "保持原图，不加任何修饰",
            OutputPreset::Padding => "四周加背景留白",
            OutputPreset::Rounded => "背景留白 + 原图圆角",
            OutputPreset::Shadow => "背景留白 + 柔和投影",
            OutputPreset::Card => "背景留白 + 圆角 + 投影",
        }
    }

    pub fn has_radius(self) -> bool {
        matches!(self, OutputPreset::Rounded | OutputPreset::Card)
    }

    pub fn has_shadow(self) -> bool {
        matches!(self, OutputPreset::Shadow | OutputPreset::Card)
    }
}

/// 一次输出使用的外观：预设 + 背景色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutputStyle {
    pub preset: OutputPreset,
    pub background: Rgba,
}

pub const DEFAULT_BACKGROUND: &str = "#F2F2F7";

impl Default for OutputStyle {
    fn default() -> Self {
        Self {
            preset: OutputPreset::None,
            background: Rgba::from_hex(DEFAULT_BACKGROUND).unwrap_or(Rgba::new(242, 242, 247, 255)),
        }
    }
}

impl OutputStyle {
    /// 从设置值解析；未知预设按 none，非法颜色回默认背景。
    pub fn from_parts(preset: &str, background: &str) -> Self {
        Self {
            preset: OutputPreset::from_slug(preset).unwrap_or(OutputPreset::None),
            background: Rgba::from_hex(background).unwrap_or_else(|| {
                Rgba::from_hex(DEFAULT_BACKGROUND).unwrap_or(Rgba::new(242, 242, 247, 255))
            }),
        }
    }

    /// 覆盖层可传更佳预设；空/未知按设置值。
    pub fn with_override(self, preset: Option<&str>) -> Self {
        match preset.and_then(OutputPreset::from_slug) {
            Some(preset) => Self { preset, ..self },
            None => self,
        }
    }
}

/// 输出几何计划（全部像素）。`image_origin` 是原图左上角在输出画布的位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub padding: u32,
    pub radius: u32,
    pub shadow_blur: u32,
    pub shadow_offset_y: i32,
    pub output_w: u32,
    pub output_h: u32,
    pub image_origin_x: u32,
    pub image_origin_y: u32,
}

/// 按 1x 设计表计算缩放后的像素计划。
/// 表：padding 24（shadow/card 32）；radius 16；shadow blur 24、offsetY 8。
pub fn plan(preset: OutputPreset, image_w: u32, image_h: u32, scale: f64) -> Plan {
    let scale = if scale.is_finite() && scale > 1.0 {
        scale
    } else {
        1.0
    };
    let px = |points: f64| -> u32 { (points * scale).round().max(0.0) as u32 };
    let (padding_pt, radius_pt, blur_pt, offset_pt) = match preset {
        OutputPreset::None => (0.0, 0.0, 0.0, 0.0),
        OutputPreset::Padding => (24.0, 0.0, 0.0, 0.0),
        OutputPreset::Rounded => (24.0, 16.0, 0.0, 0.0),
        OutputPreset::Shadow => (32.0, 0.0, 24.0, 8.0),
        OutputPreset::Card => (32.0, 16.0, 24.0, 8.0),
    };
    let padding = px(padding_pt);
    let radius = px(radius_pt).min(image_w.min(image_h) / 2);
    Plan {
        padding,
        radius,
        shadow_blur: px(blur_pt),
        shadow_offset_y: (offset_pt * scale).round() as i32,
        output_w: image_w.saturating_add(padding.saturating_mul(2)).max(1),
        output_h: image_h.saturating_add(padding.saturating_mul(2)).max(1),
        image_origin_x: padding,
        image_origin_y: padding,
    }
}

/// 圆角矩形有符号距离：< 0 在内部（像素中心口径）。
fn rounded_rect_distance(x: f64, y: f64, left: f64, top: f64, w: f64, h: f64, radius: f64) -> f64 {
    let half_w = w / 2.0;
    let half_h = h / 2.0;
    let cx = left + half_w;
    let cy = top + half_h;
    let radius = radius.clamp(0.0, half_w.min(half_h));
    let qx = (x - cx).abs() - (half_w - radius);
    let qy = (y - cy).abs() - (half_h - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - radius
}

/// 平滑阶跃：edge0→0，edge1→1。
fn smoothstep(edge0: f64, edge1: f64, value: f64) -> f64 {
    if (edge1 - edge0).abs() < f64::EPSILON {
        return if value >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blend_pixel(dst: &mut [u8], src: [f64; 4], alpha: f64) {
    let alpha = alpha.clamp(0.0, 1.0);
    for channel in 0..4 {
        let under = dst[channel] as f64;
        let value = under * (1.0 - alpha) + src[channel] * alpha;
        dst[channel] = value.round().clamp(0.0, 255.0) as u8;
    }
}

/// 合成输出 RGBA8；`None` 原样返回 input（调用方应避免重编码）。
pub fn compose_rgba(
    input: &[u8],
    image_w: u32,
    image_h: u32,
    style: OutputStyle,
    scale: f64,
) -> Result<Vec<u8>, String> {
    let expected = image_w as usize * image_h as usize * 4;
    if image_w == 0 || image_h == 0 || input.len() != expected {
        return Err(format!(
            "图像尺寸不匹配：期望 {expected}，实际 {}",
            input.len()
        ));
    }
    if style.preset == OutputPreset::None {
        return Ok(input.to_vec());
    }
    let plan = plan(style.preset, image_w, image_h, scale);
    let width = plan.output_w as usize;
    let height = plan.output_h as usize;
    let bg = style.background;
    let mut out = vec![0u8; width * height * 4];
    for pixel in out.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[bg.r, bg.g, bg.b, 255]);
    }
    let img_left = plan.image_origin_x as f64;
    let img_top = plan.image_origin_y as f64;
    let img_w = image_w as f64;
    let img_h = image_h as f64;
    // 阴影：先画在背景上，再覆盖原图。
    if style.preset.has_shadow() && plan.shadow_blur > 0 {
        let blur = plan.shadow_blur as f64;
        let left = img_left;
        let top = img_top + plan.shadow_offset_y as f64;
        let radius = plan.radius as f64;
        for y in 0..height {
            for x in 0..width {
                let distance = rounded_rect_distance(
                    x as f64 + 0.5,
                    y as f64 + 0.5,
                    left,
                    top,
                    img_w,
                    img_h,
                    radius,
                );
                // 内部满强度；外部按 blur 平滑衰减。
                let falloff = if distance <= 0.0 {
                    1.0
                } else {
                    1.0 - smoothstep(0.0, blur * 1.5, distance)
                };
                let alpha = 0.35 * falloff;
                if alpha <= 0.002 {
                    continue;
                }
                let offset = (y * width + x) * 4;
                blend_pixel(&mut out[offset..offset + 4], [0.0, 0.0, 0.0, 255.0], alpha);
            }
        }
    }
    // 原图：圆角时按有符号距离算覆盖率（抗锯齿），否则矩形直贴。
    let radius = plan.radius as f64;
    for sy in 0..image_h as usize {
        for sx in 0..image_w as usize {
            let src_offset = (sy * image_w as usize + sx) * 4;
            let src = [
                input[src_offset] as f64,
                input[src_offset + 1] as f64,
                input[src_offset + 2] as f64,
                input[src_offset + 3] as f64,
            ];
            let coverage = if style.preset.has_radius() && radius > 0.0 {
                let distance = rounded_rect_distance(
                    sx as f64 + 0.5,
                    sy as f64 + 0.5,
                    0.0,
                    0.0,
                    img_w,
                    img_h,
                    radius,
                );
                (0.5 - distance).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if coverage <= 0.0 {
                continue;
            }
            let dx = plan.image_origin_x as usize + sx;
            let dy = plan.image_origin_y as usize + sy;
            if dx >= width || dy >= height {
                continue;
            }
            let dst_offset = (dy * width + dx) * 4;
            let src_alpha = src[3] / 255.0 * coverage;
            if src_alpha > 0.0 {
                blend_pixel(&mut out[dst_offset..dst_offset + 4], src, src_alpha);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            bytes.extend_from_slice(&color);
        }
        bytes
    }

    fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * width + x) * 4) as usize;
        [
            rgba[offset],
            rgba[offset + 1],
            rgba[offset + 2],
            rgba[offset + 3],
        ]
    }

    fn style(preset: &str) -> OutputStyle {
        OutputStyle {
            preset: OutputPreset::from_slug(preset).unwrap(),
            background: Rgba::new(255, 255, 255, 255),
        }
    }

    #[test]
    fn none_preset_is_byte_identical_and_zero_padding() {
        let input = solid(8, 6, [10, 20, 30, 255]);
        let plan = plan(OutputPreset::None, 8, 6, 2.0);
        assert_eq!((plan.padding, plan.output_w, plan.output_h), (0, 8, 6));
        assert_eq!(plan.image_origin_x, 0);
        let out = compose_rgba(&input, 8, 6, OutputStyle::default(), 2.0).unwrap();
        assert_eq!(out, input, "none 预设必须逐字节不变");
    }

    #[test]
    fn padding_adds_background_border_and_scale() {
        let input = solid(10, 8, [255, 0, 0, 255]);
        let p = plan(OutputPreset::Padding, 10, 8, 1.0);
        assert_eq!((p.padding, p.output_w, p.output_h), (24, 58, 56));
        assert_eq!((p.image_origin_x, p.image_origin_y), (24, 24));
        let out = compose_rgba(&input, 10, 8, style("padding"), 1.0).unwrap();
        assert_eq!(out.len(), 58 * 56 * 4);
        assert_eq!(pixel(&out, 58, 0, 0), [255, 255, 255, 255]);
        assert_eq!(pixel(&out, 58, 24, 24), [255, 0, 0, 255]);
        assert_eq!(pixel(&out, 58, 33, 31), [255, 0, 0, 255]);
        assert_eq!(pixel(&out, 58, 34, 32), [255, 255, 255, 255]);
        // 2x：数量按像素翻倍
        let plan2 = plan(OutputPreset::Padding, 20, 16, 2.0);
        assert_eq!(
            (plan2.padding, plan2.output_w, plan2.output_h),
            (48, 116, 112)
        );
    }

    #[test]
    fn rounded_clips_corners_to_background() {
        let input = solid(40, 40, [255, 0, 0, 255]);
        let out = compose_rgba(&input, 40, 40, style("rounded"), 1.0).unwrap();
        let width = plan(OutputPreset::Rounded, 40, 40, 1.0).output_w;
        // 图像区域左上角像素（24,24）在圆角外 → 背景；中心仍是红。
        assert_eq!(pixel(&out, width, 24, 24), [255, 255, 255, 255]);
        assert_eq!(pixel(&out, width, 44, 44), [255, 0, 0, 255]);
    }

    #[test]
    fn card_adds_shadow_below_image() {
        let input = solid(60, 40, [255, 0, 0, 255]);
        let out = compose_rgba(&input, 60, 40, style("card"), 1.0).unwrap();
        let p = plan(OutputPreset::Card, 60, 40, 1.0);
        assert_eq!((p.padding, p.radius, p.shadow_blur), (32, 16, 24));
        assert_eq!((p.output_w, p.output_h), (124, 104));
        // 图像正下方（阴影中心）比纯背景暗
        let below = pixel(&out, p.output_w, 62, 32 + 40 + 14);
        assert!(
            below[0] < 250 && below[1] < 250,
            "下方应有阴影，实际 {below:?}"
        );
        // 图像中心仍是原图
        assert_eq!(pixel(&out, p.output_w, 62, 52), [255, 0, 0, 255]);
        // 阴影 preset 无圆角：图像角点仍是红色
        let shadow = compose_rgba(&input, 60, 40, style("shadow"), 1.0).unwrap();
        assert_eq!(pixel(&shadow, p.output_w, 32, 32), [255, 0, 0, 255]);
        // card 圆角：图像角点被裁掉（露出下面的阴影/背景，不再是红色）
        let corner = pixel(&out, p.output_w, 32, 32);
        assert!(
            corner[0] < 255 && corner[0] == corner[1] && corner[1] == corner[2],
            "角点应透明露出阴影：{corner:?}"
        );
    }

    #[test]
    fn style_parsing_falls_back_and_override_wins() {
        let parsed = OutputStyle::from_parts("fancy", "red");
        assert_eq!(parsed.preset, OutputPreset::None);
        assert_eq!(parsed.background, Rgba::new(242, 242, 247, 255));
        let base = OutputStyle::from_parts("padding", "#000000");
        assert_eq!(base.with_override(Some("card")).preset, OutputPreset::Card);
        assert_eq!(
            base.with_override(Some("bogus")).preset,
            OutputPreset::Padding
        );
        assert_eq!(base.with_override(None).preset, OutputPreset::Padding);
    }
}
