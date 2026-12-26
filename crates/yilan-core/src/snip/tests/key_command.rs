use super::*;

fn cmd(c: char) -> Option<KeyCommand> {
    resolve_char(c, Modifiers::cmd())
}

fn cmd_shift(c: char) -> Option<KeyCommand> {
    resolve_char(c, Modifiers::cmd_shift())
}

fn bare(c: char) -> Option<KeyCommand> {
    resolve_char(c, Modifiers::NONE)
}

#[test]
fn command_channel_wins_over_bare_letters() {
    // ⌘S 若被裸字母吃掉会变成「微调向下」
    assert_eq!(cmd('s'), Some(KeyCommand::SaveAs));
    assert_eq!(
        bare('s'),
        Some(KeyCommand::FineNudge {
            dx: 0.0,
            dy: FINE_NUDGE_STEP
        })
    );
    assert_eq!(cmd('a'), Some(KeyCommand::SelectAll));
    assert_eq!(
        bare('a'),
        Some(KeyCommand::FineNudge {
            dx: -FINE_NUDGE_STEP,
            dy: 0.0
        })
    );
    assert_eq!(cmd('c'), Some(KeyCommand::Copy));
    assert_eq!(bare('c'), Some(KeyCommand::PickColor));
}

#[test]
fn undo_redo_clear_are_distinct_and_prioritized() {
    assert_eq!(cmd('z'), Some(KeyCommand::Undo));
    assert_eq!(cmd('y'), Some(KeyCommand::Redo));
    // M23 B7：⌘⇧Z 是重做别名（不再清空）；清空全部标注走 ⌘⌫ / ⌘Delete。
    assert_eq!(cmd_shift('z'), Some(KeyCommand::Redo));
    assert_ne!(cmd_shift('z'), Some(KeyCommand::Undo));
    assert_ne!(cmd_shift('z'), Some(KeyCommand::Clear));
    assert_eq!(
        resolve(KeyInput::new(Key::Backspace, Modifiers::cmd())),
        Some(KeyCommand::Clear)
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Delete, Modifiers::cmd())),
        Some(KeyCommand::Clear)
    );
    assert_eq!(bare('z'), None);
    assert_eq!(bare('y'), None);
}

#[test]
fn m23_save_keys_align_with_frontend() {
    // M23：⌘S 与 ⌘⇧S 同为保存（与 ui/src/lib/snip/keys.ts 同口径）。
    assert_eq!(cmd('s'), Some(KeyCommand::SaveAs));
    assert_eq!(cmd_shift('s'), Some(KeyCommand::SaveAs));
    assert_eq!(cmd('t'), Some(KeyCommand::Pin));
    assert_eq!(cmd('r'), Some(KeyCommand::RotateText));
    assert_eq!(cmd('o'), Some(KeyCommand::Ocr));
}

#[test]
fn full_screen_is_cmd_f_and_select_all_is_cmd_a() {
    assert_eq!(cmd('f'), Some(KeyCommand::FullScreen));
    assert_eq!(cmd_shift('f'), Some(KeyCommand::FullScreen));
    assert_eq!(cmd('a'), Some(KeyCommand::SelectAll));
    // 裸 f 是画笔工具，不能被全屏吃掉；裸 a 是微调
    assert_eq!(bare('f'), None);
    assert_eq!(cmd('q'), None);
}

#[test]
fn command_arrow_expands_and_shift_arrow_shrinks() {
    assert_eq!(
        resolve(KeyInput::new(Key::Left, Modifiers::cmd())),
        Some(KeyCommand::ExpandEdge(Edge::Left))
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Right, Modifiers::ctrl())),
        Some(KeyCommand::ExpandEdge(Edge::Right))
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Up, Modifiers::cmd())),
        Some(KeyCommand::ExpandEdge(Edge::Top))
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Down, Modifiers::cmd())),
        Some(KeyCommand::ExpandEdge(Edge::Bottom))
    );

    // ⇧ + 方向 = 该边向内缩，不能写成扩张
    assert_eq!(
        resolve(KeyInput::new(Key::Left, Modifiers::shift())),
        Some(KeyCommand::ShrinkEdge(Edge::Left))
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Down, Modifiers::shift())),
        Some(KeyCommand::ShrinkEdge(Edge::Bottom))
    );

    // 裸方向键 = 整块移动 1pt
    assert_eq!(
        resolve(KeyInput::new(Key::Left, Modifiers::NONE)),
        Some(KeyCommand::Nudge {
            dx: -NUDGE_STEP,
            dy: 0.0
        })
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Down, Modifiers::NONE)),
        Some(KeyCommand::Nudge {
            dx: 0.0,
            dy: NUDGE_STEP
        })
    );
}

#[test]
fn ctrl_letters_are_not_command_letters() {
    assert_eq!(resolve_char('s', Modifiers::ctrl()), None);
    assert_eq!(resolve_char('a', Modifiers::ctrl()), None);
    assert_eq!(resolve_char('z', Modifiers::ctrl()), None);
}

#[test]
fn bare_control_keys_map_to_session_actions() {
    assert_eq!(
        resolve(KeyInput::new(Key::Escape, Modifiers::NONE)),
        Some(KeyCommand::Cancel)
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Return, Modifiers::NONE)),
        Some(KeyCommand::Commit)
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Tab, Modifiers::NONE)),
        Some(KeyCommand::ToggleWindowDetect)
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Space, Modifiers::NONE)),
        Some(KeyCommand::ToggleToolbar)
    );
    assert_eq!(bare('\u{60}'), Some(KeyCommand::ToggleCursor));
    assert_eq!(bare(','), Some(KeyCommand::PrevSelection));
    assert_eq!(bare('.'), Some(KeyCommand::NextSelection));
}

#[test]
fn delete_accepts_both_keycodes() {
    assert_eq!(
        resolve(KeyInput::new(Key::Delete, Modifiers::NONE)),
        Some(KeyCommand::DeleteAnnotation)
    );
    assert_eq!(
        resolve(KeyInput::new(Key::Backspace, Modifiers::NONE)),
        Some(KeyCommand::DeleteAnnotation)
    );
}

#[test]
fn wasd_fine_nudges_are_a_tenth_of_a_point() {
    assert_eq!(
        bare('w'),
        Some(KeyCommand::FineNudge {
            dx: 0.0,
            dy: -FINE_NUDGE_STEP
        })
    );
    assert_eq!(
        bare('d'),
        Some(KeyCommand::FineNudge {
            dx: FINE_NUDGE_STEP,
            dy: 0.0
        })
    );
    assert!((FINE_NUDGE_STEP - 0.1).abs() < 1e-12);
}

#[test]
fn size_and_style_keys_are_reachable() {
    assert_eq!(bare('['), Some(KeyCommand::LineWidthStep(false)));
    assert_eq!(bare(']'), Some(KeyCommand::LineWidthStep(true)));
    assert_eq!(
        bare('1'),
        Some(KeyCommand::SetLineWidth(LINE_WIDTH_PRESET_1))
    );
    assert_eq!(
        bare('2'),
        Some(KeyCommand::SetLineWidth(LINE_WIDTH_PRESET_2))
    );
    assert_eq!(
        bare('9'),
        Some(KeyCommand::SetFontSize(FONT_SIZE_PRESET_SMALL))
    );
    assert_eq!(
        bare('0'),
        Some(KeyCommand::SetFontSize(FONT_SIZE_PRESET_LARGE))
    );
    assert_eq!(bare('-'), Some(KeyCommand::StepSize(false)));
    assert_eq!(bare('='), Some(KeyCommand::StepSize(true)));
    assert_eq!(bare('b'), Some(KeyCommand::Bold));
}

#[test]
fn uppercase_and_keycodes_normalize() {
    assert_eq!(Key::from_char('S'), Key::Char('s'));
    assert_eq!(Key::from_char('\u{1b}'), Key::Escape);
    assert_eq!(Key::from_char('\r'), Key::Return);
    assert_eq!(Key::from_char('\t'), Key::Tab);
    assert_eq!(Key::from_char(' '), Key::Space);
    assert_eq!(Key::from_char('\u{7f}'), Key::Delete);
    assert_eq!(
        resolve_char('S', Modifiers::cmd()),
        Some(KeyCommand::SaveAs)
    );
}

#[test]
fn alt_and_unknown_keys_do_not_fire() {
    assert_eq!(resolve_char('s', Modifiers::alt()), None);
    assert_eq!(resolve(KeyInput::new(Key::Escape, Modifiers::alt())), None);
    assert_eq!(bare('q'), None);
    assert_eq!(cmd('q'), None);
}
