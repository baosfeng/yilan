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
/// 可配置最大高度的下限 / 上限（像素）。默认仍为 [`MAX_HEIGHT`]。
pub const MIN_MAX_HEIGHT: u32 = 32_768;
pub const MAX_MAX_HEIGHT: u32 = 400_000;
/// 拼接结果最大宽度（像素，护栏）。
pub const MAX_WIDTH: u32 = 16_384;
/// 拼接缓冲区的字节预算（护栏）：高度上限放宽到 400000 后防大面积选区把内存吃光。
pub const MAX_STITCH_BYTES: usize = 512 * 1024 * 1024;
/// 滚动模式（设置键 `snip.scrollMode`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollMode {
    /// 自动向下滚动（原有行为，首段无变化可翻转方向重试）。
    Auto,
    /// 手动：不发滚轮，driver 定时抓帧匹配合并，用户按 Enter 完成。
    Manual,
    /// 自动向上滚动（到顶即停，不翻转方向）。
    Up,
}

impl ScrollMode {
    pub const ALL: [ScrollMode; 3] = [ScrollMode::Auto, ScrollMode::Manual, ScrollMode::Up];

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "auto" => Some(Self::Auto),
            "manual" => Some(Self::Manual),
            "up" => Some(Self::Up),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Up => "up",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动滚动",
            Self::Manual => "手动滚动",
            Self::Up => "向上滚动",
        }
    }
}

/// 一次滚动截图的执行计划（纯逻辑）：模式决定的滚动方向与自动推进策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollPlan {
    pub mode: ScrollMode,
    pub max_height: u32,
    /// +1 向下 / -1 向上（manual 不消费方向，见 `auto_scroll`）。
    pub direction: i32,
    pub auto_scroll: bool,
    /// 首段无变化时是否允许翻转方向重试（仅 auto）。
    pub flip_on_first_no_change: bool,
}

/// `maxHeight` 归一：超界夹到 32768..=400000。
pub fn clamp_max_height(value: i64) -> u32 {
    value.clamp(MIN_MAX_HEIGHT as i64, MAX_MAX_HEIGHT as i64) as u32
}

/// 由模式与最大高度得出执行计划（未知模式按 auto 处理）。
pub fn plan(mode: ScrollMode, max_height: i64) -> ScrollPlan {
    ScrollPlan {
        mode,
        max_height: clamp_max_height(max_height),
        direction: if mode == ScrollMode::Up { -1 } else { 1 },
        auto_scroll: mode != ScrollMode::Manual,
        flip_on_first_no_change: mode == ScrollMode::Auto,
    }
}

/// 滚动截图的最终状态（三态，覆盖层状态条按此上色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollStop {
    /// 自动滚到内容尽头 / 手动按 Enter 完成。
    Success,
    /// 中途停下（跳变 / 重叠不足 / 上限 / 用户停止），但已有可保存前段。
    Partial,
    /// 首段失败 / 没有有效内容 / 首段无法滚动。
    Failed,
}

impl ScrollStop {
    /// 稳定状态码（DTO `status`）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Partial => "partial",
            Self::Failed => "failed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Success => "长截图完成",
            Self::Partial => "长截图部分完成",
            Self::Failed => "长截图失败",
        }
    }
}

/// 退出原因 + 已拼段数 → 三态（纯函数，reason 取 `StitchOutcome::code` 或 desktop 的 reason 码）。
pub fn classify_stop(reason: &str, segments: usize) -> ScrollStop {
    if segments == 0 {
        return ScrollStop::Failed;
    }
    match reason {
        "complete" => ScrollStop::Success,
        "no_change" if segments >= 2 => ScrollStop::Success,
        "no_scroll" if segments >= 2 => ScrollStop::Partial,
        "no_scroll" => ScrollStop::Failed,
        "cancelled" | "jump" | "too_small" | "full" => ScrollStop::Partial,
        _ => ScrollStop::Failed,
    }
}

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
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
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
    max_height: u32,
    max_bytes: usize,
}

impl Stitcher {
    /// 首段：直接作为底图。
    pub fn new(first: Frame) -> Self {
        Self::with_limit(first, MAX_HEIGHT)
    }

    /// 自定义最大高度（设置键 `snip.scrollMaxHeight`，已由 [`clamp_max_height`] 夹紧）。
    pub fn with_limit(first: Frame, max_height: u32) -> Self {
        Self::with_budget(first, max_height, MAX_STITCH_BYTES)
    }

    /// 同 [`Stitcher::with_limit`]，但可指定字节预算（单测用）。
    pub fn with_budget(first: Frame, max_height: u32, max_bytes: usize) -> Self {
        let rows = first.row_hashes();
        Self {
            width: first.width,
            height: first.height,
            rgba: first.rgba,
            rows,
            segments: 1,
            max_height: max_height.clamp(MIN_MAX_HEIGHT, MAX_MAX_HEIGHT),
            max_bytes: max_bytes.max(1),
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

    pub fn max_height(&self) -> u32 {
        self.max_height
    }

    pub fn rows(&self) -> &[u64] {
        &self.rows
    }

    /// 追加一帧；`expected_delta` 只用于同名候选的择优（像素）。
    pub fn push(&mut self, next: &Frame, expected_delta: usize) -> StitchOutcome {
        if next.width != self.width {
            return StitchOutcome::Jump;
        }
        if self.width > MAX_WIDTH {
            return StitchOutcome::Full;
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
        if self.segments >= MAX_SEGMENTS || self.height >= self.max_height {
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
        if height > self.max_height as usize {
            return StitchOutcome::Full;
        }
        let stride = self.width as usize * 4;
        if height
            .checked_mul(stride)
            .is_none_or(|bytes| bytes > self.max_bytes)
        {
            return StitchOutcome::Full;
        }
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
