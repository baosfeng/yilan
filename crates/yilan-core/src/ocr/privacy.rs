//! 隐私打码候选：白名单正则命中手机号 / 邮箱 / 身份证号 / 银行卡号。
//!
//! 口径（M11.2）：
//! - **白名单显式列举**四类，不做「像敏感信息就报」的模糊判定；
//! - 每条命中都要过**边界**（前后不是数字，避免从长数字串里截一段）与**校验**
//!   （身份证校验位 / 银行卡 Luhn），版本号、金额、尺寸、日期这类普通数字不报；
//! - 候选框取命中所在文本块的**整框**：块内若混着非敏感文字也会被打码，偏安全；
//!   精确到词需要字符级切分，Vision 不给，不臆造。

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::{NormRect, PixelRect, TextBlock};

/// 敏感信息类别（白名单，新增类别必须同时加正则、边界与校验）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Phone,
    Email,
    IdCard,
    BankCard,
}

impl Category {
    /// 判定与输出都用这个顺序，保证结果稳定可断言。
    pub const ALL: [Self; 4] = [Self::Phone, Self::Email, Self::IdCard, Self::BankCard];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Email => "email",
            Self::IdCard => "id_card",
            Self::BankCard => "bank_card",
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Phone => 0,
            Self::Email => 1,
            Self::IdCard => 2,
            Self::BankCard => 3,
        }
    }
}

/// 一个可打码的候选：命中类别 + 原样文本 + 所在块 + 整框。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub category: Category,
    /// 原样命中的文本（可能带空格 / 连字符）。
    pub text: String,
    pub block_index: usize,
    /// 归一化框（原点左下，同 `TextBlock.bbox`）。
    pub bbox: NormRect,
    /// 像素框（原点左上，马赛克直接用它）。
    pub pixel: PixelRect,
}

/// 各类别命中数（CLI / 面板展示用）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryCounts {
    pub phone: usize,
    pub email: usize,
    pub id_card: usize,
    pub bank_card: usize,
}

impl CategoryCounts {
    pub fn add(&mut self, category: Category) {
        match category {
            Category::Phone => self.phone += 1,
            Category::Email => self.email += 1,
            Category::IdCard => self.id_card += 1,
            Category::BankCard => self.bank_card += 1,
        }
    }

    pub fn total(&self) -> usize {
        self.phone + self.email + self.id_card + self.bank_card
    }
}

// 邮箱：本地部分 @ 域名，域名至少一段点分，顶级域 2–24 个字母。
static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+.[A-Za-z]{2,24}").expect("邮箱正则")
});

// 手机号：11 位，1[3-9] 开头；容许中间单个空格或连字符（OCR 会把号码分块）。
static PHONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"1[3-9][0-9](?:[ -]?[0-9]{4}){2}").expect("手机号正则"));

// 身份证：18 位，年份段限定 18xx/19xx/20xx，月日段限定合法范围；校验位再验一次。
static ID_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[1-9][0-9]{5}(?:18|19|20)[0-9]{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12][0-9]|3[01])[0-9]{3}[0-9Xx]",
    )
    .expect("身份证正则")
});

// 银行卡：16–19 位，紧凑或四位一组带单空格。Luhn 校验在 accept 里做。
static BANK_CARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[1-9][0-9]{3}(?:[ ]?[0-9]{4}){3}(?:[ ]?[0-9]{1,3})?").expect("银行卡正则")
});

/// 扫描全部文本块，返回按「块序 + 类别序」排好的候选。
pub fn detect(blocks: &[TextBlock]) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        scan(&PHONE, Category::Phone, index, block, phone_ok, &mut out);
        scan(
            &EMAIL,
            Category::Email,
            index,
            block,
            |_, _, _| true,
            &mut out,
        );
        scan(
            &ID_CARD,
            Category::IdCard,
            index,
            block,
            |whole, start, end| id_card_ok(&whole[start..end]),
            &mut out,
        );
        scan(
            &BANK_CARD,
            Category::BankCard,
            index,
            block,
            bank_card_ok,
            &mut out,
        );
    }
    out.sort_by(|a, b| {
        a.block_index
            .cmp(&b.block_index)
            .then_with(|| a.category.rank().cmp(&b.category.rank()))
    });
    out
}

/// 按类别计数。
pub fn counts(candidates: &[Candidate]) -> CategoryCounts {
    let mut counts = CategoryCounts::default();
    for candidate in candidates {
        counts.add(candidate.category);
    }
    counts
}

fn scan<F>(
    regex: &Regex,
    category: Category,
    block_index: usize,
    block: &TextBlock,
    accept: F,
    out: &mut Vec<Candidate>,
) where
    // accept(整块文本, 命中起点, 命中终点)：边界判定必须看命中位置前后的字符，
    // 只给命中片段会丢上下文（身份证里的 11 位片段会被误判成手机号）。
    F: Fn(&str, usize, usize) -> bool,
{
    for found in regex.find_iter(&block.text) {
        let (start, end) = (found.start(), found.end());
        let text = &block.text[start..end];
        if text.is_empty() || !accept(&block.text, start, end) {
            continue;
        }
        // 同一块内同类别同文本只留一条（同一号码在一行里重复出现时不重复报）。
        if out.iter().any(|item| {
            item.block_index == block_index && item.category == category && item.text == text
        }) {
            continue;
        }
        out.push(Candidate {
            category,
            text: text.to_string(),
            block_index,
            bbox: block.bbox,
            pixel: block.pixel,
        });
    }
}

/// 边界判定：命中片段前后都不能是数字，否则说明它只是某个长数字的一部分。
fn standalone(text: &str, start: usize, end: usize) -> bool {
    let bytes = text.as_bytes();
    let before = start.checked_sub(1).and_then(|idx| bytes.get(idx));
    let after = bytes.get(end);
    !matches!(before, Some(byte) if byte.is_ascii_digit())
        && !matches!(after, Some(byte) if byte.is_ascii_digit())
}

fn phone_ok(whole: &str, start: usize, end: usize) -> bool {
    let candidates = &whole[start..end];
    let digits: String = candidates.chars().filter(char::is_ascii_digit).collect();
    digits.len() == 11 && standalone(whole, start, end)
}

fn bank_card_ok(whole: &str, start: usize, end: usize) -> bool {
    let digits: String = whole[start..end]
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    (16..=19).contains(&digits.len()) && standalone(whole, start, end) && luhn_ok(&digits)
}

/// 银行卡 Luhn 校验：普通 16 位数字很难偶然通过，能挡掉版本号 / 时间戳。
// `is_multiple_of` 要到 1.87 才稳定，本仓 MSRV 是 1.85，保留取模写法。
#[allow(clippy::manual_is_multiple_of)]
fn luhn_ok(digits: &str) -> bool {
    if digits.is_empty() {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for byte in digits.bytes().rev() {
        if !byte.is_ascii_digit() {
            return false;
        }
        let mut digit = u32::from(byte - b'0');
        if double {
            digit *= 2;
            if digit > 9 {
                digit -= 9;
            }
        }
        sum += digit;
        double = !double;
    }
    sum % 10 == 0
}

const ID_WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
const ID_CHECK_CODES: [char; 11] = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'];

/// 18 位身份证校验位（GB 11643-1999）：加权和 mod 11 查表，末位比对。
fn id_card_ok(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 18 {
        return false;
    }
    let mut sum = 0u32;
    for (index, weight) in ID_WEIGHTS.iter().enumerate() {
        let Some(digit) = (bytes[index] as char).to_digit(10) else {
            return false;
        };
        sum += digit * weight;
    }
    let expected = ID_CHECK_CODES[(sum % 11) as usize];
    (bytes[17] as char).to_ascii_uppercase() == expected
}
