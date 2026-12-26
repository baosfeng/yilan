//! 贴图窗键位解析：与 `PinCommand` 一一对应（契约 §1.9 / §2）。
//!
//! `esc` / `⌘W` 关闭（进恢复池）、`⇧esc` 销毁、中键重置在视图层处理；
//! M23 B11：`⌘C` 复制图像、`⌘S` 保存（与右键菜单 / 真实窗口动作同入口）；
//! `+` / `-` 以中心为锚 ×1.2，`⌃+` / `⌃-` 调透明度 0.1，`1`–`6` 变换。
//! 空格（M11.6）进入贴图内再标注（复用覆盖层标注窗）。

use crate::snip::key_command::{Key, KeyInput, Modifiers};
use crate::snip::pin_image::{PinTransform, PIN_KEY_ZOOM_STEP};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinCommand {
    /// 关闭到恢复池。
    Close,
    /// ⇧esc：不进恢复池。
    Destroy,
    /// 中键：重置缩放与不透明度。
    Reset,
    /// ⌘⇧C：复制来源纯文本。
    CopySource,
    /// M23 B11：⌘C 复制图像（写图像剪贴板）。
    CopyImage,
    /// M23 B11：⌘S 保存（复用现有保存路径 / 当前格式）。
    Save,
    /// 乘法缩放比例（>1 放大）。
    Zoom(f64),
    /// 透明度步数（每步 0.1）。
    Alpha(f64),
    /// `1`–`6` 画面变换。
    Transform(PinTransform),
    /// 空格：进入贴图内再标注。
    Edit,
}

/// 先 ⌘ 通道、再 ⌃ 通道、最后裸键；顺序不可换（⌘W 不能被裸键吃掉）。
pub fn resolve(input: KeyInput) -> Option<PinCommand> {
    if input.mods.cmd {
        let Key::Char(key) = input.key else {
            return None;
        };
        return match key {
            'w' => Some(PinCommand::Close),
            'c' if input.mods.shift => Some(PinCommand::CopySource),
            'c' => Some(PinCommand::CopyImage),
            's' if !input.mods.shift => Some(PinCommand::Save),
            _ => None,
        };
    }
    if input.key == Key::Escape {
        let escape = input.key;
        let _ = escape;
        return Some(if input.mods.shift {
            PinCommand::Destroy
        } else {
            PinCommand::Close
        });
    }
    // M23 B11：空格经 `Key::from_char(' ')` 归为 `Key::Space`，必须在 Char 解构前处理；
    // 否则「Space 再标注」恒为 None（右键菜单按契约展示该键位）。
    if input.key == Key::Space {
        return Some(PinCommand::Edit);
    }
    let Key::Char(key) = input.key else {
        return None;
    };
    if input.mods.ctrl {
        return match key {
            '+' | '=' => Some(PinCommand::Alpha(1.0)),
            '-' => Some(PinCommand::Alpha(-1.0)),
            _ => None,
        };
    }
    if input.mods.alt {
        return None;
    }
    match key {
        '+' | '=' => Some(PinCommand::Zoom(PIN_KEY_ZOOM_STEP)),
        '-' => Some(PinCommand::Zoom(1.0 / PIN_KEY_ZOOM_STEP)),
        ' ' => Some(PinCommand::Edit),
        _ => PinTransform::from_key(key).map(PinCommand::Transform),
    }
}

pub fn resolve_char(key: char, mods: Modifiers) -> Option<PinCommand> {
    resolve(KeyInput::char(key, mods))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_closes_and_shift_escape_destroys() {
        assert_eq!(
            resolve_char('\u{1b}', Modifiers::NONE),
            Some(PinCommand::Close)
        );
        assert_eq!(
            resolve_char('\u{1b}', Modifiers::shift()),
            Some(PinCommand::Destroy)
        );
    }

    #[test]
    fn command_w_closes_but_bare_c_is_not_copy_source() {
        assert_eq!(resolve_char('w', Modifiers::cmd()), Some(PinCommand::Close));
        assert_eq!(
            resolve_char('c', Modifiers::cmd_shift()),
            Some(PinCommand::CopySource)
        );
        // M23：⌘C 复制图像（与 ⌘⇧C 复制来源文本区分）；裸 c 仍不是命令。
        assert_eq!(
            resolve_char('c', Modifiers::cmd()),
            Some(PinCommand::CopyImage)
        );
        assert_eq!(
            resolve_char('C', Modifiers::cmd()),
            Some(PinCommand::CopyImage)
        );
        assert_eq!(resolve_char('c', Modifiers::NONE), None);
    }

    #[test]
    fn m23_command_s_saves_and_keeps_existing_keys() {
        assert_eq!(resolve_char('s', Modifiers::cmd()), Some(PinCommand::Save));
        assert_eq!(resolve_char('S', Modifiers::cmd()), Some(PinCommand::Save));
        assert_eq!(resolve_char('s', Modifiers::NONE), None);
        assert_eq!(resolve_char('s', Modifiers::cmd_shift()), None);
        // 既有键位不动。
        assert_eq!(resolve_char(' ', Modifiers::NONE), Some(PinCommand::Edit));
        assert_eq!(
            resolve_char('=', Modifiers::NONE),
            Some(PinCommand::Zoom(PIN_KEY_ZOOM_STEP))
        );
        // ⌘W/Esc/⇧Esc 语义不变。
        assert_eq!(resolve_char('w', Modifiers::cmd()), Some(PinCommand::Close));
        assert_eq!(
            resolve_char('\u{1b}', Modifiers::NONE),
            Some(PinCommand::Close)
        );
        assert_eq!(
            resolve_char('\u{1b}', Modifiers::shift()),
            Some(PinCommand::Destroy)
        );
    }

    #[test]
    fn zoom_keys_step_by_twenty_percent() {
        assert_eq!(
            resolve_char('=', Modifiers::NONE),
            Some(PinCommand::Zoom(PIN_KEY_ZOOM_STEP))
        );
        match resolve_char('-', Modifiers::NONE) {
            Some(PinCommand::Zoom(ratio)) => assert!((ratio - 1.0 / 1.2).abs() < 1e-12),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn control_takes_priority_over_bare_zoom() {
        assert_eq!(
            resolve_char('=', Modifiers::ctrl()),
            Some(PinCommand::Alpha(1.0))
        );
        assert_eq!(
            resolve_char('-', Modifiers::ctrl()),
            Some(PinCommand::Alpha(-1.0))
        );
        // ⌃1 不是变换（避免与系统快捷键冲突）
        assert_eq!(resolve_char('1', Modifiers::ctrl()), None);
    }

    #[test]
    fn digits_map_to_six_transforms() {
        for (key, transform) in [
            ('1', PinTransform::RotateCw),
            ('2', PinTransform::RotateCcw),
            ('3', PinTransform::MirrorH),
            ('4', PinTransform::MirrorV),
            ('5', PinTransform::Grayscale),
            ('6', PinTransform::Invert),
        ] {
            assert_eq!(
                resolve_char(key, Modifiers::NONE),
                Some(PinCommand::Transform(transform))
            );
        }
        assert_eq!(resolve_char('7', Modifiers::NONE), None);
    }
}
