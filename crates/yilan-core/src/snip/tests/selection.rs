use super::*;

fn selected(rect: Rect) -> SelectionState {
    let mut state = SelectionState::new();
    state.press(rect.origin());
    state.drag(Point::new(rect.max_x(), rect.max_y()));
    state.release();
    state
}

#[test]
fn drag_from_any_corner_yields_positive_rect_with_min_side() {
    let mut state = SelectionState::new();
    state.press(Point::new(120.0, 90.0));
    state.drag(Point::new(20.0, 30.0));
    assert_eq!(state.phase, SelectionPhase::Dragging);
    assert_eq!(state.rect, Rect::new(20.0, 30.0, 100.0, 60.0));
    state.release();
    assert_eq!(state.phase, SelectionPhase::Selected);

    let mut tiny = SelectionState::new();
    tiny.press(Point::new(10.0, 10.0));
    tiny.drag(Point::new(10.2, 9.9));
    assert_eq!(tiny.rect, Rect::new(10.0, 9.9, 1.0, 1.0));
}

#[test]
fn click_without_drag_returns_to_idle() {
    let mut state = SelectionState::new();
    state.press(Point::new(10.0, 10.0));
    assert_eq!(state.phase, SelectionPhase::Pressing);
    state.release();
    assert_eq!(state.phase, SelectionPhase::Idle);
    assert_eq!(state.rect, Rect::default());
}

#[test]
fn eight_handles_move_only_their_own_edges() {
    let base = Rect::new(10.0, 20.0, 100.0, 80.0);
    let cases = [
        (Handle::TopLeft, Point::new(5.0, 15.0)),
        (Handle::Top, Point::new(60.0, 15.0)),
        (Handle::TopRight, Point::new(200.0, 15.0)),
        (Handle::Left, Point::new(5.0, 60.0)),
        (Handle::Right, Point::new(200.0, 60.0)),
        (Handle::BottomLeft, Point::new(5.0, 200.0)),
        (Handle::Bottom, Point::new(60.0, 200.0)),
        (Handle::BottomRight, Point::new(200.0, 200.0)),
    ];
    for (handle, at) in cases {
        let mut state = selected(base);
        state.begin_adjust(handle, base.origin());
        state.adjust_to(at);
        assert_eq!(state.phase, SelectionPhase::Adjusting);
        let rect = state.rect;
        match handle {
            Handle::TopLeft => {
                assert_eq!(rect.min_x(), 5.0);
                assert_eq!(rect.min_y(), 15.0);
                assert_eq!(rect.max_x(), base.max_x());
                assert_eq!(rect.max_y(), base.max_y());
            }
            Handle::Top => {
                assert_eq!(rect.min_y(), 15.0);
                assert_eq!(rect.min_x(), base.min_x());
                assert_eq!(rect.max_y(), base.max_y());
            }
            Handle::TopRight => {
                assert_eq!(rect.max_x(), 200.0);
                assert_eq!(rect.min_y(), 15.0);
                assert_eq!(rect.min_x(), base.min_x());
            }
            Handle::Left => {
                assert_eq!(rect.min_x(), 5.0);
                assert_eq!(rect.max_y(), base.max_y());
            }
            Handle::Right => {
                assert_eq!(rect.max_x(), 200.0);
                assert_eq!(rect.min_y(), base.min_y());
            }
            Handle::BottomLeft => {
                assert_eq!(rect.min_x(), 5.0);
                assert_eq!(rect.max_y(), 200.0);
                assert_eq!(rect.max_x(), base.max_x());
            }
            Handle::Bottom => {
                assert_eq!(rect.max_y(), 200.0);
                assert_eq!(rect.min_y(), base.min_y());
            }
            Handle::BottomRight => {
                assert_eq!(rect.max_x(), 200.0);
                assert_eq!(rect.max_y(), 200.0);
                assert_eq!(rect.min_x(), base.min_x());
            }
            Handle::Move => {}
        }
    }
}

#[test]
fn press_inside_selection_adjusts_instead_of_creating() {
    let base = Rect::new(10.0, 20.0, 100.0, 80.0);
    let mut state = selected(base);
    // 角锚点 → 对应手柄
    state.press(Point::new(110.0, 100.0));
    assert_eq!(state.phase, SelectionPhase::Adjusting);
    assert_eq!(state.handle, Some(Handle::BottomRight));

    // 内部空白 → 整体移动
    let mut state = selected(base);
    state.press(Point::new(60.0, 60.0));
    assert_eq!(state.handle, Some(Handle::Move));

    // 区域外 → 新建
    let mut state = selected(base);
    state.press(Point::new(500.0, 500.0));
    assert_eq!(state.phase, SelectionPhase::Pressing);
    assert_eq!(state.handle, None);
}

#[test]
fn move_handle_translates_only() {
    let base = Rect::new(10.0, 20.0, 100.0, 80.0);
    let mut state = selected(base);
    state.begin_adjust(Handle::Move, Point::new(50.0, 50.0));
    state.adjust_to(Point::new(60.0, 55.0));
    assert_eq!(state.rect, Rect::new(20.0, 25.0, 100.0, 80.0));
}

#[test]
fn aspect_lock_keeps_ratio_while_dragging() {
    let mut state = SelectionState::new();
    state.set_aspect(Some(2.0));
    state.press(Point::new(0.0, 0.0));
    state.drag(Point::new(100.0, 10.0));
    assert_eq!(state.rect.w / state.rect.h, 2.0);
    assert_eq!(state.rect.w, 100.0);

    // 反向拖动时锚点仍贴在按下点
    let mut state = SelectionState::new();
    state.set_aspect(Some(2.0));
    state.press(Point::new(100.0, 100.0));
    state.drag(Point::new(20.0, 90.0));
    assert_eq!(state.rect.w / state.rect.h, 2.0);

    // 关闭等比后恢复自由拖拽
    state.set_aspect(None);
    state.drag(Point::new(20.0, 20.0));
    assert_eq!(state.rect, Rect::new(20.0, 20.0, 80.0, 80.0));
}

#[test]
fn space_switches_drag_to_move_without_resizing() {
    let mut state = SelectionState::new();
    state.press(Point::new(0.0, 0.0));
    state.drag(Point::new(100.0, 50.0));
    state.toggle_space_move(Point::new(100.0, 50.0));
    state.drag(Point::new(130.0, 90.0));
    assert_eq!(state.rect, Rect::new(30.0, 40.0, 100.0, 50.0));
    state.release();
    assert_eq!(state.phase, SelectionPhase::Selected);
}

#[test]
fn escape_cancels_and_double_click_enters_editing() {
    let base = Rect::new(10.0, 20.0, 100.0, 80.0);
    let mut state = selected(base);
    assert!(state.double_click(Point::new(20.0, 30.0)));
    assert_eq!(state.phase, SelectionPhase::Editing);

    let mut state = selected(base);
    assert!(!state.double_click(Point::new(500.0, 500.0)));
    assert_eq!(state.phase, SelectionPhase::Selected);
    state.cancel();
    assert_eq!(state.phase, SelectionPhase::Cancelled);
}

#[test]
fn commit_requires_a_positive_rect() {
    let mut state = SelectionState::new();
    assert!(!state.commit());
    let mut state = selected(Rect::new(0.0, 0.0, 20.0, 20.0));
    assert!(state.commit());
    assert_eq!(state.phase, SelectionPhase::Committed);
}

#[test]
fn handle_visibility_uses_forty_point_threshold() {
    let mut state = selected(Rect::new(0.0, 0.0, 40.0, 40.0));
    assert!(state.handle_visible());
    state.rect = Rect::new(0.0, 0.0, 39.9, 40.0);
    assert!(!state.handle_visible());

    // 小选区仍可命中锚点（不拦命中）
    assert_eq!(
        hit_handle(Rect::new(0.0, 0.0, 20.0, 20.0), Point::new(0.0, 0.0)),
        Some(Handle::TopLeft)
    );
    assert_eq!(
        hit_handle(Rect::new(0.0, 0.0, 20.0, 20.0), Point::new(60.0, 60.0)),
        None
    );
}

#[test]
fn arrow_semantics_expand_outward_and_shrink_inward() {
    let base = Rect::new(10.0, 20.0, 100.0, 80.0);
    let mut state = selected(base);

    state.expand_edge(Edge::Left, 1.0);
    assert_eq!(state.rect, Rect::new(9.0, 20.0, 101.0, 80.0));
    state.expand_edge(Edge::Top, 1.0);
    assert_eq!(state.rect, Rect::new(9.0, 19.0, 101.0, 81.0));
    state.expand_edge(Edge::Right, 1.0);
    assert_eq!(state.rect.w, 102.0);
    state.expand_edge(Edge::Bottom, 1.0);
    assert_eq!(state.rect.h, 82.0);

    state.shrink_edge(Edge::Left, 1.0);
    assert_eq!(state.rect, Rect::new(10.0, 19.0, 101.0, 82.0));
    // 缩到最小 1pt 不再变
    state.rect = Rect::new(0.0, 0.0, 1.0, 1.0);
    state.shrink_edge(Edge::Left, 5.0);
    state.shrink_edge(Edge::Top, 5.0);
    assert_eq!(state.rect, Rect::new(0.0, 0.0, 1.0, 1.0));
}

#[test]
fn nudge_moves_selection_by_one_point() {
    let mut state = selected(Rect::new(10.0, 20.0, 100.0, 80.0));
    state.nudge(1.0, -1.0);
    assert_eq!(state.rect, Rect::new(11.0, 19.0, 100.0, 80.0));

    let mut idle = SelectionState::new();
    idle.nudge(1.0, 1.0);
    assert_eq!(idle.rect, Rect::default());
}
