//! 输出变换（M16.4）：旋转 90/180/270 归一与缩放比例的纯计划逻辑。
//!
//! 像素旋转用既有 RgbaBuffer，缩放用既有 Bitmap::resized（desktop 侧）。

use crate::snip::combine::ensure_canvas;

pub const MIN_SCALE_PERCENT: u32 = 10;
pub const MAX_SCALE_PERCENT: u32 = 400;
pub const DEFAULT_SCALE_PERCENT: u32 = 100;

/// 角度归一：仅接受 90° 整数倍；负数 / 超过 360° 按模 360 归一到 0/90/180/270。
pub fn normalize_rotate(degrees: i32) -> Result<u32, String> {
    if degrees % 90 != 0 {
        return Err("旋转角度仅支持 90° 的整数倍".to_string());
    }
    Ok(degrees.rem_euclid(360) as u32)
}

/// 缩放百分比钳制到 10..=400。
pub fn clamp_scale_percent(percent: i64) -> u32 {
    percent.clamp(MIN_SCALE_PERCENT as i64, MAX_SCALE_PERCENT as i64) as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransformPlan {
    pub rotate: u32,
    pub scale_percent: u32,
    pub source_w: u32,
    pub source_h: u32,
    pub output_w: u32,
    pub output_h: u32,
}

/// 先旋转（90/270 交换宽高）再缩放；尺寸四舍五入且至少 1px，受画布护栏保护。
pub fn plan_transform(
    width: u32,
    height: u32,
    rotate: i32,
    scale_percent: i64,
) -> Result<TransformPlan, String> {
    if width == 0 || height == 0 {
        return Err("图像尺寸无效".to_string());
    }
    let rotate = normalize_rotate(rotate)?;
    let scale_percent = clamp_scale_percent(scale_percent);
    let (rotated_w, rotated_h) = if rotate == 90 || rotate == 270 {
        (height as u64, width as u64)
    } else {
        (width as u64, height as u64)
    };
    let scaled = |side: u64| -> u64 { ((side * scale_percent as u64 + 50) / 100).max(1) };
    let (output_w, output_h) = ensure_canvas(scaled(rotated_w), scaled(rotated_h), "变换后")?;
    Ok(TransformPlan {
        rotate,
        scale_percent,
        source_w: width,
        source_h: height,
        output_w,
        output_h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_normalizes_multiples_of_ninety() {
        assert_eq!(normalize_rotate(0).unwrap(), 0);
        assert_eq!(normalize_rotate(90).unwrap(), 90);
        assert_eq!(normalize_rotate(180).unwrap(), 180);
        assert_eq!(normalize_rotate(270).unwrap(), 270);
        assert_eq!(normalize_rotate(360).unwrap(), 0);
        assert_eq!(normalize_rotate(450).unwrap(), 90);
        assert_eq!(normalize_rotate(-90).unwrap(), 270);
        assert_eq!(normalize_rotate(-450).unwrap(), 270);
        assert!(normalize_rotate(45).unwrap_err().contains("90°"));
        assert!(normalize_rotate(-30).unwrap_err().contains("90°"));
    }

    #[test]
    fn scale_percent_is_clamped_to_ten_through_four_hundred() {
        assert_eq!(clamp_scale_percent(-50), 10);
        assert_eq!(clamp_scale_percent(0), 10);
        assert_eq!(clamp_scale_percent(9), 10);
        assert_eq!(clamp_scale_percent(10), 10);
        assert_eq!(clamp_scale_percent(100), 100);
        assert_eq!(clamp_scale_percent(400), 400);
        assert_eq!(clamp_scale_percent(401), 400);
        assert_eq!(clamp_scale_percent(9_999), 400);
    }

    #[test]
    fn plan_swaps_axes_and_rounds_proportionally() {
        let rot90 = plan_transform(40, 30, 90, 100).unwrap();
        assert_eq!((rot90.output_w, rot90.output_h), (30, 40));
        let rot270 = plan_transform(40, 30, 270, 100).unwrap();
        assert_eq!((rot270.output_w, rot270.output_h), (30, 40));
        let rot180 = plan_transform(40, 30, 180, 100).unwrap();
        assert_eq!((rot180.output_w, rot180.output_h), (40, 30));
        let half = plan_transform(40, 30, 90, 50).unwrap();
        assert_eq!((half.output_w, half.output_h), (15, 20));
        let up = plan_transform(40, 30, 270, 150).unwrap();
        assert_eq!((up.output_w, up.output_h), (45, 60));
        let rounded = plan_transform(5, 3, 0, 50).unwrap();
        assert_eq!((rounded.output_w, rounded.output_h), (3, 2));
        let one = plan_transform(1, 1, 0, 10).unwrap();
        assert_eq!((one.output_w, one.output_h), (1, 1));
        let clamped = plan_transform(100, 100, 0, 1).unwrap();
        assert_eq!(clamped.scale_percent, 10);
        assert_eq!((clamped.output_w, clamped.output_h), (10, 10));
    }

    #[test]
    fn plan_rejects_invalid_size_angle_and_overflow() {
        assert!(plan_transform(0, 10, 90, 100)
            .unwrap_err()
            .contains("尺寸无效"));
        assert!(plan_transform(10, 10, 45, 100).unwrap_err().contains("90°"));
        let overflow = plan_transform(10_000, 10_000, 0, 400);
        assert!(overflow.unwrap_err().contains("变换后图像过大"));
    }
}
