//! 窗内键位解析。
//!
//! **解析顺序是硬口径**（契约 §1.11 / M23 B7）：带 ⌘ 的组合先走字母分支，否则 ⌘A / ⌘S / ⌘Z
//! 会被裸字母分支吃掉。`⌘⇧Z` 与 `⌘Y` 同为重做、`⌘⌫` = 清空全部标注（按钮需确认）、
//! `⌘⇧S` 与 `⌘S` 同为保存；都必须先于同字母的短组合匹配。

use crate::snip::geometry::Edge;

/// 方向键移动步长（裸方向键）。
pub const NUDGE_STEP: f64 = 1.0;
/// `a d w s` 微调步长。
pub const FINE_NUDGE_STEP: f64 = 0.1;
/// `1` 键的线宽预设。
pub const LINE_WIDTH_PRESET_1: f64 = 1.0;
/// `2` 键的线宽预设。
pub const LINE_WIDTH_PRESET_2: f64 = 2.0;
/// `9` 键的字号预设。
pub const FONT_SIZE_PRESET_SMALL: f64 = 9.0;
/// `0` 键的字号预设。
pub const FONT_SIZE_PRESET_LARGE: f64 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        cmd: false,
        shift: false,
        alt: false,
        ctrl: false,
    };

    pub const fn cmd() -> Self {
        Self {
            cmd: true,
            ..Self::NONE
        }
    }

    pub const fn ctrl() -> Self {
        Self {
            ctrl: true,
            ..Self::NONE
        }
    }

    pub const fn shift() -> Self {
        Self {
            shift: true,
            ..Self::NONE
        }
    }

    pub const fn alt() -> Self {
        Self {
            alt: true,
            ..Self::NONE
        }
    }

    pub const fn cmd_shift() -> Self {
        Self {
            cmd: true,
            shift: true,
            alt: false,
            ctrl: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Return,
    Tab,
    Space,
    Delete,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Char(char),
}

impl Key {
    /// 键码 → 语义键：字母一律小写化，`\x1b` / `\r` / `\t` 等按语义归类。
    pub fn from_char(c: char) -> Self {
        match c {
            '\u{1b}' => Self::Escape,
            '\r' | '\n' => Self::Return,
            '\t' => Self::Tab,
            ' ' => Self::Space,
            '\u{7f}' => Self::Delete,
            '\u{8}' => Self::Backspace,
            other => Self::Char(other.to_ascii_lowercase()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub key: Key,
    pub mods: Modifiers,
}

impl KeyInput {
    pub const fn new(key: Key, mods: Modifiers) -> Self {
        Self { key, mods }
    }

    pub fn char(c: char, mods: Modifiers) -> Self {
        Self::new(Key::from_char(c), mods)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyCommand {
    Cancel,
    Commit,
    ToggleCursor,
    ToggleToolbar,
    PrevSelection,
    NextSelection,
    ToggleWindowDetect,
    DeleteAnnotation,
    Nudge {
        dx: f64,
        dy: f64,
    },
    FineNudge {
        dx: f64,
        dy: f64,
    },
    /// ⌘/⌃ + 方向：该边向外扩 1pt。
    ExpandEdge(Edge),
    /// ⇧ + 方向：该边向内缩 1pt。
    ShrinkEdge(Edge),
    PickColor,
    RestoreSelection,
    SaveAs,
    Copy,
    Pin,
    SelectAll,
    Undo,
    Redo,
    /// ⌘⌫：清空全部标注（前端按钮需确认；⌘⇧Z 让给重做别名）。
    Clear,
    RotateText,
    Ocr,
    /// ⌘F：立即以整屏为选区提交（全屏截图）。
    FullScreen,
    /// `-` / `=`：按当前工具解释为线宽或字号步进；`true` = 增大。
    StepSize(bool),
    /// `[` / `]`：线宽步进；`true` = 加粗。
    LineWidthStep(bool),
    SetLineWidth(f64),
    SetFontSize(f64),
    Bold,
}

/// 纯解析入口：先 ⌘ 通道，再裸键通道。
pub fn resolve(input: KeyInput) -> Option<KeyCommand> {
    if input.mods.cmd || input.mods.ctrl {
        return resolve_command_channel(input);
    }
    if input.mods.alt {
        return None;
    }
    resolve_bare(input)
}

pub fn resolve_char(c: char, mods: Modifiers) -> Option<KeyCommand> {
    resolve(KeyInput::char(c, mods))
}

fn edge_for(key: Key) -> Option<Edge> {
    match key {
        Key::Left => Some(Edge::Left),
        Key::Right => Some(Edge::Right),
        Key::Up => Some(Edge::Top),
        Key::Down => Some(Edge::Bottom),
        _ => None,
    }
}

/// ⌘ / ⌃ 通道：方向键 = 单边外扩；⌘ + 字母 = 命令表。
fn resolve_command_channel(input: KeyInput) -> Option<KeyCommand> {
    if let Some(edge) = edge_for(input.key) {
        return Some(KeyCommand::ExpandEdge(edge));
    }
    if !input.mods.cmd {
        return None;
    }
    // M23 B7：清空全部标注 = ⌘⌫ / ⌘Delete（必须在 Char 解构前处理，⌘⇧Z 是同字母重做别名）。
    if input.key == Key::Delete || input.key == Key::Backspace {
        return Some(KeyCommand::Clear);
    }
    let Key::Char(c) = input.key else {
        return None;
    };
    let shift = input.mods.shift;
    let command = match c {
        's' => KeyCommand::SaveAs,
        'c' => KeyCommand::Copy,
        't' => KeyCommand::Pin,
        'a' => KeyCommand::SelectAll,
        'z' if shift => KeyCommand::Redo,
        'z' => KeyCommand::Undo,
        'y' => KeyCommand::Redo,
        'r' => KeyCommand::RotateText,
        'o' => KeyCommand::Ocr,
        'f' => KeyCommand::FullScreen,
        _ => return None,
    };
    Some(command)
}

fn resolve_bare(input: KeyInput) -> Option<KeyCommand> {
    let shift = input.mods.shift;
    match input.key {
        Key::Escape => Some(KeyCommand::Cancel),
        Key::Return => Some(KeyCommand::Commit),
        Key::Tab => Some(KeyCommand::ToggleWindowDetect),
        Key::Space => Some(KeyCommand::ToggleToolbar),
        Key::Delete | Key::Backspace => Some(KeyCommand::DeleteAnnotation),
        Key::Left => Some(arrow_command(Edge::Left, shift)),
        Key::Right => Some(arrow_command(Edge::Right, shift)),
        Key::Up => Some(arrow_command(Edge::Top, shift)),
        Key::Down => Some(arrow_command(Edge::Bottom, shift)),
        Key::Char(c) => bare_char(c),
    }
}

fn arrow_command(edge: Edge, shift: bool) -> KeyCommand {
    if shift {
        return KeyCommand::ShrinkEdge(edge);
    }
    let (dx, dy) = match edge {
        Edge::Left => (-NUDGE_STEP, 0.0),
        Edge::Right => (NUDGE_STEP, 0.0),
        Edge::Top => (0.0, -NUDGE_STEP),
        Edge::Bottom => (0.0, NUDGE_STEP),
    };
    KeyCommand::Nudge { dx, dy }
}

fn bare_char(c: char) -> Option<KeyCommand> {
    let command = match c {
        '`' => KeyCommand::ToggleCursor,
        ',' => KeyCommand::PrevSelection,
        '.' => KeyCommand::NextSelection,
        'a' => KeyCommand::FineNudge {
            dx: -FINE_NUDGE_STEP,
            dy: 0.0,
        },
        'd' => KeyCommand::FineNudge {
            dx: FINE_NUDGE_STEP,
            dy: 0.0,
        },
        'w' => KeyCommand::FineNudge {
            dx: 0.0,
            dy: -FINE_NUDGE_STEP,
        },
        's' => KeyCommand::FineNudge {
            dx: 0.0,
            dy: FINE_NUDGE_STEP,
        },
        'c' => KeyCommand::PickColor,
        'r' => KeyCommand::RestoreSelection,
        '[' => KeyCommand::LineWidthStep(false),
        ']' => KeyCommand::LineWidthStep(true),
        '1' => KeyCommand::SetLineWidth(LINE_WIDTH_PRESET_1),
        '2' => KeyCommand::SetLineWidth(LINE_WIDTH_PRESET_2),
        '9' => KeyCommand::SetFontSize(FONT_SIZE_PRESET_SMALL),
        '0' => KeyCommand::SetFontSize(FONT_SIZE_PRESET_LARGE),
        '-' => KeyCommand::StepSize(false),
        '=' => KeyCommand::StepSize(true),
        'b' => KeyCommand::Bold,
        _ => return None,
    };
    Some(command)
}

#[cfg(test)]
#[path = "tests/key_command.rs"]
mod tests;
