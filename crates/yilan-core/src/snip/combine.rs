//! 多图合并（M16.4）：布局 / 间距 / 背景与画布尺寸的纯计划逻辑。
//!
//! 像素合成与落盘在 desktop snip/history_output.rs；这里只算画布与落点。

use crate::snip::annotation::Rgba;

/// 合并布局；slug 用于 IPC（冻结）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombineLayout {
    Vertical,
    Horizontal,
    Grid2,
}

impl CombineLayout {
    pub const ALL: [Self; 3] = [Self::Vertical, Self::Horizontal, Self::Grid2];
    pub const SLUGS: [&'static str; 3] = ["vertical", "horizontal", "grid2"];

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "vertical" => Some(Self::Vertical),
            "horizontal" => Some(Self::Horizontal),
            "grid2" => Some(Self::Grid2),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
            Self::Grid2 => "grid2",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Vertical => "竖排",
            Self::Horizontal => "横排",
            Self::Grid2 => "2 列",
        }
    }
}

pub const DEFAULT_GAP: u32 = 16;
pub const MAX_GAP: u32 = 200;
pub const MAX_COMBINE_IMAGES: usize = 12;
/// 输出画布护栏：单边上限（px）与总像素上限（128M px × 4B = 512 MiB）。
pub const MAX_CANVAS_SIDE: u32 = 32_768;
pub const MAX_CANVAS_PIXELS: u64 = 128_000_000;

/// 合并参数：gap 钳制 0..=MAX_GAP；背景按不透明填充（alpha 固定 255）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombineOptions {
    pub layout: CombineLayout,
    pub gap: u32,
    pub background: Rgba,
}

impl CombineOptions {
    pub fn new(layout: CombineLayout, gap: i64, background: Rgba) -> Self {
        Self {
            layout,
            gap: gap.clamp(0, MAX_GAP as i64) as u32,
            background: Rgba::new(background.r, background.g, background.b, 255),
        }
    }
}

/// 单张图在输出画布上的像素位置与尺寸。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CombinePlan {
    pub output_w: u32,
    pub output_h: u32,
    pub placements: Vec<Placement>,
}

/// 画布溢出护栏（合并 / 变换共用）；返回收窄后的尺寸。
pub(crate) fn ensure_canvas(width: u64, height: u64, prefix: &str) -> Result<(u32, u32), String> {
    if width > MAX_CANVAS_SIDE as u64
        || height > MAX_CANVAS_SIDE as u64
        || width.saturating_mul(height) > MAX_CANVAS_PIXELS
    {
        return Err(format!(
            "{prefix}图像过大：{width} × {height} px（单边上限 {MAX_CANVAS_SIDE}，总像素上限 {MAX_CANVAS_PIXELS}）"
        ));
    }
    Ok((width as u32, height as u32))
}

/// 按布局算出输出画布与每张图的落点；空 / 单张 / 超限均返回中文错误。
pub fn plan(sizes: &[(u32, u32)], options: CombineOptions) -> Result<CombinePlan, String> {
    if sizes.len() < 2 {
        return Err("至少选择两张截图进行合并".to_string());
    }
    if sizes.len() > MAX_COMBINE_IMAGES {
        return Err(format!("一次最多合并 {MAX_COMBINE_IMAGES} 张截图"));
    }
    if sizes.iter().any(|&(w, h)| w == 0 || h == 0) {
        return Err("图像尺寸无效".to_string());
    }
    let gap = options.gap as u64;
    match options.layout {
        CombineLayout::Vertical => vertical(sizes, gap),
        CombineLayout::Horizontal => horizontal(sizes, gap),
        CombineLayout::Grid2 => grid2(sizes, gap),
    }
}

fn summed(sizes: &[(u32, u32)], pick: impl Fn(u32, u32) -> u64, gap: u64) -> Option<u64> {
    sizes
        .iter()
        .try_fold(0u64, |acc, &(w, h)| acc.checked_add(pick(w, h)))
        .and_then(|sum| sum.checked_add(gap.checked_mul(sizes.len() as u64 - 1)?))
}

fn vertical(sizes: &[(u32, u32)], gap: u64) -> Result<CombinePlan, String> {
    let output_w = sizes.iter().map(|&(w, _)| w as u64).max().unwrap_or(1);
    let output_h = summed(sizes, |_, h| h as u64, gap)
        .ok_or_else(|| "合并后图像过大：尺寸溢出".to_string())?;
    let (w, h) = ensure_canvas(output_w, output_h, "合并后")?;
    let mut y = 0u64;
    let mut placements = Vec::with_capacity(sizes.len());
    for &(iw, ih) in sizes {
        placements.push(Placement {
            x: ((output_w - iw as u64) / 2) as u32,
            y: y as u32,
            w: iw,
            h: ih,
        });
        y += ih as u64 + gap;
    }
    Ok(CombinePlan {
        output_w: w,
        output_h: h,
        placements,
    })
}

fn horizontal(sizes: &[(u32, u32)], gap: u64) -> Result<CombinePlan, String> {
    let output_h = sizes.iter().map(|&(_, h)| h as u64).max().unwrap_or(1);
    let output_w = summed(sizes, |w, _| w as u64, gap)
        .ok_or_else(|| "合并后图像过大：尺寸溢出".to_string())?;
    let (w, h) = ensure_canvas(output_w, output_h, "合并后")?;
    let mut x = 0u64;
    let mut placements = Vec::with_capacity(sizes.len());
    for &(iw, ih) in sizes {
        placements.push(Placement {
            x: x as u32,
            y: ((output_h - ih as u64) / 2) as u32,
            w: iw,
            h: ih,
        });
        x += iw as u64 + gap;
    }
    Ok(CombinePlan {
        output_w: w,
        output_h: h,
        placements,
    })
}

fn grid2(sizes: &[(u32, u32)], gap: u64) -> Result<CombinePlan, String> {
    let rows = sizes.len().div_ceil(2);
    let col_w = [
        sizes
            .iter()
            .step_by(2)
            .map(|&(w, _)| w as u64)
            .max()
            .unwrap_or(1),
        sizes
            .iter()
            .skip(1)
            .step_by(2)
            .map(|&(w, _)| w as u64)
            .max()
            .unwrap_or(1),
    ];
    let row_h: Vec<u64> = sizes
        .chunks(2)
        .map(|pair| pair.iter().map(|&(_, h)| h as u64).max().unwrap_or(0))
        .collect();
    let output_w = col_w[0] + gap + col_w[1];
    let output_h = row_h
        .iter()
        .try_fold(0u64, |acc, &h| acc.checked_add(h))
        .and_then(|sum| sum.checked_add(gap.checked_mul(rows as u64 - 1)?))
        .ok_or_else(|| "合并后图像过大：尺寸溢出".to_string())?;
    let (w, h) = ensure_canvas(output_w, output_h, "合并后")?;
    let mut row_y = Vec::with_capacity(rows);
    let mut y = 0u64;
    for &height in &row_h {
        row_y.push(y);
        y += height + gap;
    }
    let mut placements = Vec::with_capacity(sizes.len());
    for (index, &(iw, ih)) in sizes.iter().enumerate() {
        let row = index / 2;
        let col = index % 2;
        let x = if col == 0 { 0 } else { col_w[0] + gap };
        placements.push(Placement {
            x: x as u32,
            y: row_y[row] as u32,
            w: iw,
            h: ih,
        });
    }
    Ok(CombinePlan {
        output_w: w,
        output_h: h,
        placements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(layout: CombineLayout, gap: i64) -> CombineOptions {
        CombineOptions::new(layout, gap, Rgba::new(255, 255, 255, 255))
    }

    #[test]
    fn layout_slugs_and_labels_round_trip() {
        for layout in CombineLayout::ALL {
            assert_eq!(CombineLayout::from_slug(layout.slug()), Some(layout));
        }
        assert_eq!(
            CombineLayout::from_slug(" GRID2 "),
            Some(CombineLayout::Grid2)
        );
        assert_eq!(CombineLayout::from_slug("grid"), None);
        assert_eq!(CombineLayout::Vertical.label(), "竖排");
        assert_eq!(CombineLayout::Horizontal.label(), "横排");
        assert_eq!(CombineLayout::Grid2.label(), "2 列");
    }

    #[test]
    fn options_clamp_gap_and_force_opaque_background() {
        let low = CombineOptions::new(CombineLayout::Vertical, -5, Rgba::new(1, 2, 3, 0));
        assert_eq!(low.gap, 0);
        assert_eq!(low.background, Rgba::new(1, 2, 3, 255));
        let high = CombineOptions::new(CombineLayout::Vertical, 999, Rgba::new(0, 0, 0, 255));
        assert_eq!(high.gap, MAX_GAP);
    }

    #[test]
    fn vertical_stacks_centered_with_gap() {
        let sizes = [(10, 8), (4, 6), (20, 5)];
        let laid = plan(&sizes, options(CombineLayout::Vertical, 4)).unwrap();
        assert_eq!((laid.output_w, laid.output_h), (20, 8 + 6 + 5 + 8));
        assert_eq!(
            laid.placements,
            vec![
                Placement {
                    x: 5,
                    y: 0,
                    w: 10,
                    h: 8
                },
                Placement {
                    x: 8,
                    y: 12,
                    w: 4,
                    h: 6
                },
                Placement {
                    x: 0,
                    y: 22,
                    w: 20,
                    h: 5
                },
            ]
        );
    }

    #[test]
    fn horizontal_places_centered_with_gap() {
        let sizes = [(10, 8), (4, 6), (20, 5)];
        let laid = plan(&sizes, options(CombineLayout::Horizontal, 4)).unwrap();
        assert_eq!((laid.output_w, laid.output_h), (10 + 4 + 4 + 4 + 20, 8));
        assert_eq!(
            laid.placements,
            vec![
                Placement {
                    x: 0,
                    y: 0,
                    w: 10,
                    h: 8
                },
                Placement {
                    x: 14,
                    y: 1,
                    w: 4,
                    h: 6
                },
                Placement {
                    x: 22,
                    y: 1,
                    w: 20,
                    h: 5
                },
            ]
        );
    }

    #[test]
    fn grid2_uses_column_widths_and_row_heights() {
        let sizes = [(10, 8), (4, 6), (20, 5)];
        let laid = plan(&sizes, options(CombineLayout::Grid2, 4)).unwrap();
        assert_eq!((laid.output_w, laid.output_h), (20 + 4 + 4, 8 + 5 + 4));
        assert_eq!(
            laid.placements,
            vec![
                Placement {
                    x: 0,
                    y: 0,
                    w: 10,
                    h: 8
                },
                Placement {
                    x: 24,
                    y: 0,
                    w: 4,
                    h: 6
                },
                Placement {
                    x: 0,
                    y: 12,
                    w: 20,
                    h: 5
                },
            ]
        );
        let four = plan(
            &[(10, 8), (4, 6), (20, 5), (6, 9)],
            options(CombineLayout::Grid2, 2),
        )
        .unwrap();
        assert_eq!((four.output_w, four.output_h), (28, 8 + 2 + 9));
        assert_eq!(
            four.placements[3],
            Placement {
                x: 22,
                y: 10,
                w: 6,
                h: 9
            }
        );
    }

    #[test]
    fn plan_rejects_invalid_counts_sizes_and_overflow() {
        let one = plan(&[(10, 10)], options(CombineLayout::Vertical, 0));
        assert!(one.unwrap_err().contains("至少选择两张"));
        let many = vec![(2, 2); MAX_COMBINE_IMAGES + 1];
        assert!(plan(&many, options(CombineLayout::Vertical, 0))
            .unwrap_err()
            .contains("最多合并"));
        let zero = plan(&[(10, 10), (0, 5)], options(CombineLayout::Vertical, 0));
        assert!(zero.unwrap_err().contains("尺寸无效"));
        let tall = plan(
            &[(32768, 32768), (1, 1)],
            options(CombineLayout::Vertical, 0),
        );
        assert!(tall.unwrap_err().contains("合并后图像过大"));
        let wide = plan(
            &[(u32::MAX, 2), (u32::MAX, 2)],
            options(CombineLayout::Horizontal, 0),
        );
        assert!(wide.unwrap_err().contains("图像过大"));
    }
}
