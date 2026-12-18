//! OCR 纯逻辑：识别结果的数据契约、坐标换算与阅读顺序。
//!
//! 平台相关的识别能力在 `yilan-platform::ocr`（macOS Vision）；本模块不依赖任何平台 API，
//! 也不做 I/O，所有口径都能被单元测试直接断言。
//!
//! 坐标系两套，不许混：
//! - `NormRect`：归一化，原点**左下**（Vision `boundingBox` 原样），取值 0..=1；
//! - `PixelRect`：像素，原点**左上**（与截图/标注/导出同一套），可直接拿去打码。

pub mod privacy;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use privacy::{Candidate, Category, CategoryCounts};

/// 置信度下限：低于此值的块视为噪声丢弃（Vision 噪声块普遍 < 0.1）。
pub const MIN_CONFIDENCE: f32 = 0.1;

/// 默认识别语言：中文（简体）在前，英文兜底。
pub const DEFAULT_LANGUAGES: [&str; 2] = ["zh-Hans", "en-US"];

/// 单次识别的可选项；字段全部可选，缺省 = 旧行为（默认语言 / 1x / 非单行）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrOptions {
    #[serde(default)]
    pub languages: Option<Vec<String>>,
    #[serde(default)]
    pub scale: Option<u32>,
    #[serde(default)]
    pub single_line: Option<bool>,
}

/// 校验并补默认后的选项，平台层直接用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectiveOcrOptions {
    pub languages: Vec<String>,
    pub scale: u32,
    pub single_line: bool,
}

impl Default for EffectiveOcrOptions {
    fn default() -> Self {
        Self {
            languages: DEFAULT_LANGUAGES
                .iter()
                .map(|item| item.to_string())
                .collect(),
            scale: 1,
            single_line: false,
        }
    }
}

impl OcrOptions {
    /// 补默认并校验：scale 只接受 1 / 2；语言去空白后为空则回落默认。
    pub fn effective(&self) -> Result<EffectiveOcrOptions, OcrError> {
        let scale = self.scale.unwrap_or(1);
        if scale != 1 && scale != 2 {
            return Err(OcrError::InvalidOption(format!(
                "倍率只支持 1 或 2，收到 {scale}"
            )));
        }
        let languages: Vec<String> = self
            .languages
            .as_ref()
            .map(|list| {
                list.iter()
                    .map(|item| item.trim())
                    .filter(|item| !item.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .filter(|list: &Vec<String>| !list.is_empty())
            .unwrap_or_else(|| {
                DEFAULT_LANGUAGES
                    .iter()
                    .map(|item| item.to_string())
                    .collect()
            });
        Ok(EffectiveOcrOptions {
            languages,
            scale,
            single_line: self.single_line.unwrap_or(false),
        })
    }
}

/// 归一化矩形，原点左下、单位与图无关，取值 0..=1。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NormRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// 像素矩形，原点左上。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl NormRect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// 归一化 → 像素：先钳到 0..=1，再乘图尺寸；Y 轴翻转（左下 → 左上）。
    ///
    /// 四边分别取整后相减，相邻块不会因各自取整而互相叠压。
    pub fn to_pixel(&self, image_w: u32, image_h: u32) -> PixelRect {
        let iw = f64::from(image_w);
        let ih = f64::from(image_h);
        let x0 = (clamp01(self.x) * iw).round().clamp(0.0, iw);
        let x1 = (clamp01(self.x + self.w) * iw).round().clamp(0.0, iw);
        // 左下原点的下边 → 左上原点的下边；上边同理。
        let y0 = ((1.0 - clamp01(self.y + self.h)) * ih)
            .round()
            .clamp(0.0, ih);
        let y1 = ((1.0 - clamp01(self.y)) * ih).round().clamp(0.0, ih);
        PixelRect {
            x: x0 as u32,
            y: y0 as u32,
            w: (x1 - x0).max(0.0) as u32,
            h: (y1 - y0).max(0.0) as u32,
        }
    }

    /// 纵向重叠比例（相对较矮的那个），用于同一行判定。
    fn vertical_overlap(&self, other: &Self) -> f64 {
        let top = self.y.max(other.y);
        let bottom = (self.y + self.h).min(other.y + other.h);
        let overlap = (bottom - top).max(0.0);
        let shorter = self.h.min(other.h);
        if shorter <= 0.0 {
            0.0
        } else {
            overlap / shorter
        }
    }
}

fn clamp01(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// 平台层交回来的原始识别块（还没有像素坐标与行号）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawBlock {
    pub text: String,
    pub confidence: f32,
    pub bbox: NormRect,
}

/// 识别到的条码 / 二维码（Vision VNBarcodeObservation）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Barcode {
    /// 条码原始载荷；没有字符串载荷的条码不产出（不留空串占位）。
    pub payload: String,
    /// Vision 原始 symbology 常量，如 VNBarcodeSymbologyQR。
    pub symbology: String,
    /// 归一化框（原点左下，Vision 原样）。
    pub bbox: NormRect,
}

/// 一个可渲染 / 可打码的文本块。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    pub text: String,
    pub confidence: f32,
    /// 归一化框（原点左下，Vision 原样）
    pub bbox: NormRect,
    /// 像素框（原点左上，已翻 Y）
    pub pixel: PixelRect,
    /// 阅读顺序行号，0 起；同一行按从左到右排列。
    pub line: u32,
}

/// 一次识别的完整结果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrOutput {
    pub width: u32,
    pub height: u32,
    pub blocks: Vec<TextBlock>,
    /// `blocks` 按阅读顺序用换行连起来的纯文本（复制用）。
    pub text: String,
    /// 条码 / 二维码；旧 JSON 无此字段时按空列表反序列化。
    #[serde(default)]
    pub barcodes: Vec<Barcode>,
}

/// 识别失败原因；全部可 `Display`，调用方不需要 panic 分支。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OcrError {
    /// 当前平台没有本地 OCR 实现（非 macOS）。
    Unsupported,
    /// 读文件失败（不存在 / 无权限）。
    Io(String),
    /// 不是可解码的图片，或图片尺寸为 0。
    Decode(String),
    /// 平台识别框架报错。
    Failed(String),
    /// 选项非法（如倍率不是 1 / 2）。
    InvalidOption(String),
}

impl fmt::Display for OcrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "当前平台不支持本地 OCR（仅 macOS Vision）"),
            Self::Io(msg) => write!(f, "读取图片失败：{msg}"),
            Self::Decode(msg) => write!(f, "图片解码失败：{msg}"),
            Self::Failed(msg) => write!(f, "OCR 识别失败：{msg}"),
            Self::InvalidOption(msg) => write!(f, "OCR 选项无效：{msg}"),
        }
    }
}

impl std::error::Error for OcrError {}

impl OcrOutput {
    /// 组装结果：丢弃空白块与低置信块 → 归行 → 行内按 x 排序 → 填像素框与行号 → 拼纯文本。
    pub fn assemble(width: u32, height: u32, raw: Vec<RawBlock>) -> Self {
        let mut blocks: Vec<TextBlock> = raw
            .into_iter()
            .filter(|block| !block.text.trim().is_empty() && block.confidence >= MIN_CONFIDENCE)
            .map(|block| TextBlock {
                text: block.text.trim().to_string(),
                confidence: block.confidence,
                pixel: block.bbox.to_pixel(width, height),
                bbox: block.bbox,
                line: 0,
            })
            .collect();

        let lines = group_lines(&blocks);
        let mut ordered: Vec<TextBlock> = Vec::with_capacity(blocks.len());
        for (index, mut group) in lines.into_iter().enumerate() {
            group.sort_by_key(|&idx| blocks[idx].pixel.x);
            for idx in group {
                let mut block = blocks[idx].clone();
                block.line = index as u32;
                ordered.push(block);
            }
        }
        blocks.clear();

        let text = join_lines(&ordered);
        Self {
            width,
            height,
            blocks: ordered,
            text,
            barcodes: Vec::new(),
        }
    }

    /// 空结果（纯色图 / 无文字图 / 尺寸过小）。
    pub fn empty(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            blocks: Vec::new(),
            text: String::new(),
            barcodes: Vec::new(),
        }
    }

    /// 挂上条码结果：空 payload 丢弃（不产出无法复制的空条目）。
    pub fn with_barcodes(mut self, barcodes: Vec<Barcode>) -> Self {
        self.barcodes = barcodes
            .into_iter()
            .filter(|barcode| !barcode.payload.trim().is_empty())
            .collect();
        self
    }

    /// 单行模式：把 text 合并成一行，规则同阅读顺序拼行（两侧都是全角时不补空格）。
    /// 只改 text；blocks 的行号保留，供展示与隐私打码框定位。
    pub fn apply_single_line(&mut self) {
        let mut out = String::new();
        for block in &self.blocks {
            if needs_space(out.chars().last(), block.text.chars().next()) {
                out.push(' ');
            }
            out.push_str(&block.text);
        }
        self.text = out;
    }

    /// 空结果判定（纯色图 / 无文字图）。
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// 打码候选（手机号 / 邮箱 / 身份证 / 银行卡）。
    pub fn privacy_candidates(&self) -> Vec<Candidate> {
        privacy::detect(&self.blocks)
    }
}

/// 归行：按上下顺序扫描，纵向重叠超过较短块一半即视为同一行。
fn group_lines(blocks: &[TextBlock]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    // Vision 的 y 是「左下方原点」，y 越大越靠上，所以按上边（y + h）从大到小扫描才是人眼顺序。
    order.sort_by(|&a, &b| {
        let (a, b) = (&blocks[a], &blocks[b]);
        let top_a = a.bbox.y + a.bbox.h;
        let top_b = b.bbox.y + b.bbox.h;
        top_b
            .partial_cmp(&top_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut span = NormRect::new(0.0, 0.0, 0.0, 0.0);

    for idx in order {
        let bbox = blocks[idx].bbox;
        if current.is_empty() {
            current.push(idx);
            span = bbox;
            continue;
        }
        if span.vertical_overlap(&bbox) >= 0.5 {
            current.push(idx);
            // 行框随成员扩张，避免长块把后续小块判成新行。
            let top = span.y.min(bbox.y);
            let bottom = (span.y + span.h).max(bbox.y + bbox.h);
            span = NormRect::new(span.x, top, span.w, bottom - top);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push(idx);
            span = bbox;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// 按行拼纯文本：行间换行；同一行内，两侧都不是全角字符时才补空格（中文之间不插空格）。
fn join_lines(blocks: &[TextBlock]) -> String {
    let mut out = String::new();
    let mut current_line: Option<u32> = None;
    for block in blocks {
        match current_line {
            None => current_line = Some(block.line),
            Some(line) if line == block.line => {
                if needs_space(out.chars().last(), block.text.chars().next()) {
                    out.push(' ');
                }
            }
            Some(_) => {
                out.push('\n');
                current_line = Some(block.line);
            }
        }
        out.push_str(&block.text);
    }
    out
}

/// 两个字符都是全角（CJK / 全角标点）时不需要空格。
fn needs_space(prev: Option<char>, next: Option<char>) -> bool {
    match (prev, next) {
        (Some(a), Some(b)) => !is_wide(a) && !is_wide(b),
        _ => false,
    }
}

fn is_wide(c: char) -> bool {
    matches!(u32::from(c),
        0x2E80..=0x2FFF     // 部首 / 康熙
        | 0x3000..=0x303F   // 中文标点
        | 0x3040..=0x30FF   // 假名
        | 0x3400..=0x4DBF   // 扩展 A
        | 0x4E00..=0x9FFF   // 基本汉字
        | 0xF900..=0xFAFF   // 兼容汉字
        | 0xFE30..=0xFE4F   // 竖排标点
        | 0xFF00..=0xFF60   // 全角 ASCII
        | 0xFFE0..=0xFFE6   // 全角符号
        | 0x20000..=0x3FFFF // 扩展 B 起
    )
}

#[cfg(test)]
mod tests;
