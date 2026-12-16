//! 滚动截图拼接：行指纹、重叠匹配、顺序拼接与失败判定。
//!
//! 口径：每一帧都是同一块屏幕区域的 RGBA8 抓图；相邻帧之间只有垂直滚动，
//! 拼接 = 找到「上一帧的尾部 == 下一帧的头部」的行偏移 `delta`，然后只保留下一帧
//! 重叠区之后的新行（重叠行天然去重）。全部纯函数，可在本机用合成纹理单测。
//!
//! 失败判定：内容未变化（页面到顶/到底或不能滚）、找不到重叠（用户手动滚过 / 跳变）。

use crate::snip::geometry::Size;

/// 认定重叠所需的最少行数：再少就容易把重复纹理（纯色、条纹）认成重叠。
pub const MIN_OVERLAP_ROWS: usize = 24;
/// 判定「滚过头」而非「跳变」所需的最少对齐行数。
pub const MIN_MATCH_ROWS: usize = 4;
/// 重叠区至少要有多大比例的行指纹相同才算命中（其余视为底边悬浮条 / 噪声）。
pub const MATCH_RATIO: f64 = 0.9;
/// 命中比例相差在这个范围内时，优先取更接近期望滚动量的偏移。
pub const MATCH_RATIO_TIE: f64 = 0.02;
/// 单次滚动截图最多段数（护栏，页面无限加载时不至把内存吃光）。
pub const MAX_SEGMENTS: usize = 40;
/// 拼接结果最大高度（像素，护栏）。
pub const MAX_HEIGHT: u32 = 32_768;
/// 拼接结果最大宽度（像素，护栏）。
pub const MAX_WIDTH: u32 = 16_384;

/// 一帧抓图（RGBA8，行优先）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    /// 校验字节数：不匹配返回 `None`（不 panic）。
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return None;
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }

    /// 一行像素（长度 = width × 4）。
    pub fn row(&self, y: usize) -> &[u8] {
        let stride = self.width as usize * 4;
        &self.rgba[y * stride..(y + 1) * stride]
    }

    /// 每行指纹；拼接口径的唯一比较依据。
    pub fn row_hashes(&self) -> Vec<u64> {
        (0..self.height as usize)
            .map(|y| row_hash(self.row(y)))
            .collect()
    }

    pub fn pixel_size(&self) -> Size {
        Size::new(self.width as f64, self.height as f64)
    }
}

/// 一行像素的指纹：FNV-1a 变体（不引额外依赖，越界安全）。
pub fn row_hash(row: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for chunk in row.chunks_exact(4) {
        let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as u64;
        hash ^= word;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= row.len() as u64;
    hash.wrapping_mul(0x0000_0100_0000_01b3)
}

/// 两帧的对齐结果：`delta` = 上一帧向上滚动的行数，`overlap` = 重叠行数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub delta: usize,
    pub overlap: usize,
}

/// 在候选偏移范围内做行指纹匹配。
///
/// 候选范围是**全部可行偏移**（1..=上帧高度 − 最少重叠），按「重叠区逐行对上的
/// 比例」择优，比例接近时取与 `expected` 最近的——因此天然容错 1–2px 的滚动
/// 取整误差，也能处理页面到底时只滚了不足一屏的情况。
pub fn find_overlap(prev: &[u64], next: &[u64], expected: usize) -> Option<Overlap> {
    find_overlap_min(prev, next, expected, MIN_OVERLAP_ROWS)
}

/// 同 [`find_overlap`]，但可指定最少重叠行数：`push` 用它区分「跳变」与「滚过头」。
///
/// 容错口径：重叠区允许 `1 - MATCH_RATIO` 的行对不上（真机实测选区底边被 Dock /
/// 悬浮条盖住几个点时，整体偏移仍然可靠）；对不上的行少于 `min_rows` 或比例不足
/// 则不算命中。
pub fn find_overlap_min(
    prev: &[u64],
    next: &[u64],
    expected: usize,
    min_rows: usize,
) -> Option<Overlap> {
    if prev.is_empty() || next.is_empty() || min_rows == 0 {
        return None;
    }
    // 上一帧扣掉 delta 后至少要留 min_rows 行可重叠（下一帧更短时由 overlap 再收一次）。
    let upper = prev.len().saturating_sub(min_rows);
    if upper == 0 {
        return None;
    }
    let mut candidates: Vec<(Overlap, f64)> = Vec::new();
    let mut best_ratio = 0.0_f64;
    for delta in 1..=upper {
        let overlap = (prev.len() - delta).min(next.len());
        if overlap < min_rows {
            continue;
        }
        let Some(matches) = matching_rows(prev, next, delta, overlap) else {
            continue;
        };
        if matches < min_rows {
            continue;
        }
        let ratio = matches as f64 / overlap as f64;
        if ratio < MATCH_RATIO {
            continue;
        }
        if ratio > best_ratio {
            best_ratio = ratio;
        }
        candidates.push((Overlap { delta, overlap }, ratio));
    }
    // 比例在容差内的候选里取离期望偏移最近的；仍并列时取更小的 delta（确定性）。
    candidates
        .into_iter()
        .filter(|(_, ratio)| *ratio >= best_ratio - MATCH_RATIO_TIE)
        .min_by_key(|(overlap, _)| (overlap.delta.abs_diff(expected), overlap.delta))
        .map(|(overlap, _)| overlap)
}

/// 数 `prev[delta..delta+overlap]` 与 `next[0..overlap]` 有多少行指纹相同；
/// 超过允许的失配数立即放弃，返回 `None`。
fn matching_rows(prev: &[u64], next: &[u64], delta: usize, overlap: usize) -> Option<usize> {
    let allowed = overlap - (overlap as f64 * MATCH_RATIO).ceil() as usize;
    let mut mismatches = 0_usize;
    for index in 0..overlap {
        if prev[delta + index] != next[index] {
            mismatches += 1;
            if mismatches > allowed {
                return None;
            }
        }
    }
    Some(overlap - mismatches)
}

/// 一次 `push` 的结果（也直接当停止原因用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StitchOutcome {
    /// 追加成功：`delta` 是本次滚动行数，`overlap` 是被去重的重叠行数。
    Appended { delta: usize, overlap: usize },
    /// 内容没变：页面到顶/到底，或这块区域根本不能滚。
    NoChange,
    /// 找不到重叠：用户中途手动滚过，或页面发生跳变。
    Jump,
    /// 重叠行数不足：滚过头，接不上。
    TooSmall,
    /// 撞到段数 / 高度护栏。
    Full,
}

impl StitchOutcome {
    /// 停止拼接的原因码（IPC / 前端展示用，稳定不变）。
    pub fn code(self) -> &'static str {
        match self {
            Self::Appended { .. } => "appended",
            Self::NoChange => "no_change",
            Self::Jump => "jump",
            Self::TooSmall => "too_small",
            Self::Full => "full",
        }
    }

    /// 停止原因的中文提示（覆盖层卡片直接显示）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Appended { .. } => "已拼接",
            Self::NoChange => "页面未变化（已到顶或到底）",
            Self::Jump => "检测到跳变，已截断",
            Self::TooSmall => "滚动过大，接不上，已截断",
            Self::Full => "已达段数或高度上限",
        }
    }

    pub fn is_appended(self) -> bool {
        matches!(self, Self::Appended { .. })
    }
}

/// 拼接器：首帧进来的那一刻就确定宽度与像素口径。
#[derive(Clone, Debug)]
pub struct Stitcher {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    rows: Vec<u64>,
    segments: usize,
}

impl Stitcher {
    /// 首段：直接作为底图。
    pub fn new(first: Frame) -> Self {
        let rows = first.row_hashes();
        Self {
            width: first.width,
            height: first.height,
            rgba: first.rgba,
            rows,
            segments: 1,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn segments(&self) -> usize {
        self.segments
    }

    pub fn rows(&self) -> &[u64] {
        &self.rows
    }

    /// 追加一帧；`expected_delta` 只用于同名候选的择优（像素）。
    pub fn push(&mut self, next: &Frame, expected_delta: usize) -> StitchOutcome {
        if next.width != self.width {
            return StitchOutcome::Jump;
        }
        let next_rows = next.row_hashes();
        if next_rows.is_empty() {
            return StitchOutcome::NoChange;
        }
        // 内容完全没变：下一帧等于当前底图的最后 next.height 行。
        if self.height >= next.height
            && self.rows[self.rows.len() - next_rows.len()..] == next_rows[..]
        {
            return StitchOutcome::NoChange;
        }
        if self.segments >= MAX_SEGMENTS || self.height >= MAX_HEIGHT {
            return StitchOutcome::Full;
        }
        let Some(Overlap { delta, overlap }) = find_overlap(&self.rows, &next_rows, expected_delta)
        else {
            // 能对上但行数不够 = 滚过头；连几行都对不上 = 用户手动滚过（跳变）。
            return if find_overlap_min(&self.rows, &next_rows, expected_delta, MIN_MATCH_ROWS)
                .is_some()
            {
                StitchOutcome::TooSmall
            } else {
                StitchOutcome::Jump
            };
        };
        if overlap < MIN_OVERLAP_ROWS || delta == 0 {
            return StitchOutcome::TooSmall;
        }
        let new_rows = next.height as usize - overlap;
        if new_rows == 0 {
            return StitchOutcome::NoChange;
        }
        let height = self.height as usize + new_rows;
        if height > MAX_HEIGHT as usize || height > usize::MAX / 4 {
            return StitchOutcome::Full;
        }
        let stride = self.width as usize * 4;
        self.rgba
            .extend_from_slice(&next.rgba[overlap * stride..next.rgba.len()]);
        self.rows.extend_from_slice(&next_rows[overlap..]);
        self.height = height as u32;
        self.segments += 1;
        StitchOutcome::Appended { delta, overlap }
    }

    /// 取结果（拼接完成的整图）。
    pub fn into_frame(self) -> Frame {
        Frame {
            width: self.width,
            height: self.height,
            rgba: self.rgba,
        }
    }

    /// 结果的行指纹（验收时与整页参考图逐行对照用）。
    pub fn into_frame_with_rows(self) -> (Frame, Vec<u64>) {
        let rows = self.rows.clone();
        (self.into_frame(), rows)
    }
}

#[cfg(test)]
#[path = "tests/scroll.rs"]
mod tests;
