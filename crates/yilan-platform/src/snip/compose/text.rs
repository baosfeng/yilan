//! 文字绘制：内置 5×7 点阵，按字号放大并可旋转 90° 的整数倍。
//!
//! 只覆盖 ASCII（数字/字母/少量标点）；其它字符（如中文）画占位方框，
//! 不做字形轮廓。这是 M6 的明确取舍：不引入字体文件依赖。

use yilan_core::snip::annotation::Rgba;
use yilan_core::snip::geometry::{Point, Rect};
use yilan_core::snip::render;

use super::{Bitmap, GLYPH_COLS, GLYPH_ROWS};

/// 文本像素尺寸（与 [`Bitmap::text`] 的点阵度量一致）。
pub(super) fn measure(content: &str, size: f64) -> (f64, f64) {
    let unit = (size / GLYPH_ROWS as f64).round().max(1.0);
    let advance = (GLYPH_COLS as f64 + 1.0) * unit;
    (
        advance * content.chars().count() as f64,
        GLYPH_ROWS as f64 * unit,
    )
}

/// 按点阵度量逐字符折行：超出 `max_width` 或遇到 `\n` 时换行（与 Canvas 气泡文字同策略）。
pub(super) fn wrap_lines(content: &str, size: f64, max_width: f64) -> Vec<String> {
    let unit = (size / GLYPH_ROWS as f64).round().max(1.0);
    let advance = (GLYPH_COLS as f64 + 1.0) * unit;
    let limit = if max_width.is_finite() {
        max_width.max(advance)
    } else {
        f64::MAX
    };
    let mut lines = Vec::new();
    let mut line = String::new();
    for character in content.chars() {
        if character == '\n' {
            lines.push(std::mem::take(&mut line));
            continue;
        }
        let next_width = advance * (line.chars().count() as f64 + 1.0);
        if next_width > limit && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        line.push(character);
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

impl Bitmap {
    /// 在 `origin`（文本框左上角）画文字；`rotation` 只支持 90° 整数倍。
    pub(super) fn text(
        &mut self,
        origin: Point,
        content: &str,
        color: Rgba,
        size: f64,
        bold: bool,
        rotation: f64,
    ) {
        let unit = ((size / GLYPH_ROWS as f64).round().max(1.0)) as i32;
        let advance = (GLYPH_COLS as i32 + 1) * unit;
        let total_height = GLYPH_ROWS as i32 * unit;
        let characters: Vec<char> = content.chars().collect();
        let total_width = advance * characters.len() as i32;
        let rotation = render::normalize_rotation(rotation) as i32;
        for (index, character) in characters.iter().enumerate() {
            let left = index as i32 * advance;
            match glyph(*character) {
                Some(rows) => {
                    for (row, bits) in rows.iter().enumerate() {
                        for column in 0..GLYPH_COLS {
                            let mask = 1 << (GLYPH_COLS - 1 - column);
                            if bits & mask == 0 {
                                continue;
                            }
                            let x = left + column as i32 * unit;
                            let y = row as i32 * unit;
                            self.text_rect(
                                origin,
                                rotation,
                                total_width,
                                total_height,
                                x,
                                y,
                                unit,
                                unit,
                                color,
                            );
                            if bold {
                                self.text_rect(
                                    origin,
                                    rotation,
                                    total_width,
                                    total_height,
                                    x + unit,
                                    y,
                                    unit,
                                    unit,
                                    color,
                                );
                            }
                        }
                    }
                }
                None => {
                    // 非 ASCII：画占位方框，不做字形轮廓。
                    let box_width = GLYPH_COLS as i32 * unit;
                    let box_height = GLYPH_ROWS as i32 * unit;
                    let borders = [
                        (left, 0, box_width, unit),
                        (left, box_height - unit, box_width, unit),
                        (left, 0, unit, box_height),
                        (left + box_width - unit, 0, unit, box_height),
                    ];
                    for (x, y, width, height) in borders {
                        self.text_rect(
                            origin,
                            rotation,
                            total_width,
                            total_height,
                            x,
                            y,
                            width,
                            height,
                            color,
                        );
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_rect(
        &mut self,
        origin: Point,
        rotation: i32,
        total_width: i32,
        total_height: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        color: Rgba,
    ) {
        let (dx, dy, width, height) =
            rotated_rect(rotation, total_width, total_height, x, y, width, height);
        self.fill_rect(
            Rect::new(origin.x + dx, origin.y + dy, width, height),
            color,
        );
    }
}

/// 局部矩形 → 旋转后的矩形（绕文本框左上角，90° 步进）。
fn rotated_rect(
    rotation: i32,
    total_width: i32,
    total_height: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> (f64, f64, f64, f64) {
    let (dx, dy, width, height) = match rotation.rem_euclid(360) {
        90 => (y, total_width - x - width, height, width),
        180 => (
            total_width - x - width,
            total_height - y - height,
            width,
            height,
        ),
        270 => (total_height - y - height, x, height, width),
        _ => (x, y, width, height),
    };
    (dx as f64, dy as f64, width as f64, height as f64)
}

/// 5×7 点阵：0-9、A-Z（小写转大写）、`.` `-` `:` `/` `+` `!` `?`。
fn glyph(character: char) -> Option<[u8; GLYPH_ROWS]> {
    let index = match character {
        ' ' => return Some([0; GLYPH_ROWS]),
        '0'..='9' => character as usize - '0' as usize,
        'A'..='Z' => 10 + (character as usize - 'A' as usize),
        'a'..='z' => 10 + (character.to_ascii_uppercase() as usize - 'A' as usize),
        '.' => 36,
        '-' => 37,
        ':' => 38,
        '/' => 39,
        '+' => 40,
        '!' => 41,
        '?' => 42,
        _ => return None,
    };
    Some(FONT[index])
}

/// 每个字形 7 行，每行低 5 位从高到低对应左→右像素。
const FONT: [[u8; GLYPH_ROWS]; 43] = [
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ], // 0
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ], // 1
    [
        0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
    ], // 2
    [
        0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
    ], // 3
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ], // 4
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ], // 5
    [
        0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
    ], // 6
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ], // 7
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ], // 8
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
    ], // 9
    [
        0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
    ], // A
    [
        0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
    ], // B
    [
        0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
    ], // C
    [
        0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
    ], // D
    [
        0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
    ], // E
    [
        0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
    ], // F
    [
        0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111,
    ], // G
    [
        0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
    ], // H
    [
        0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ], // I
    [
        0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
    ], // J
    [
        0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
    ], // K
    [
        0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
    ], // L
    [
        0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
    ], // M
    [
        0b10001, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001,
    ], // N
    [
        0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
    ], // O
    [
        0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
    ], // P
    [
        0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
    ], // Q
    [
        0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
    ], // R
    [
        0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
    ], // S
    [
        0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
    ], // T
    [
        0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
    ], // U
    [
        0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
    ], // V
    [
        0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
    ], // W
    [
        0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
    ], // X
    [
        0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
    ], // Y
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
    ], // Z
    [
        0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00110,
    ], // .
    [
        0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
    ], // -
    [
        0b00000, 0b00110, 0b00110, 0b00000, 0b00110, 0b00110, 0b00000,
    ], // :
    [
        0b00000, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b00000,
    ], // /
    [
        0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
    ], // +
    [
        0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
    ], // !
    [
        0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
    ], // ?
];
