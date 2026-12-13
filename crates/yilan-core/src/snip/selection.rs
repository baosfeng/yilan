//! 选区状态机：idle → pressing → dragging → selected → adjusting（八向手柄）→ committed。
//!
//! Esc 取消、双击进编辑、拖拽新建；空格把拖拽切成「移动选区」。

use crate::snip::geometry::{
    Edge, Point, Rect, HANDLE_ANCHOR, MIN_SELECTION_SIDE, SMALL_SELECTION_SIDE,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionPhase {
    #[default]
    Idle,
    Pressing,
    Dragging,
    Selected,
    Adjusting,
    Editing,
    Committed,
    Cancelled,
}

/// 八向手柄 + 整体移动。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Move,
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Handle {
    pub const ALL: [Self; 9] = [
        Self::Move,
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
    ];

    pub fn is_corner(self) -> bool {
        matches!(
            self,
            Self::TopLeft | Self::TopRight | Self::BottomLeft | Self::BottomRight
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionState {
    pub phase: SelectionPhase,
    pub rect: Rect,
    pub handle: Option<Handle>,
    /// 等比锁（⇧），值为宽高比。
    aspect: Option<f64>,
    /// 本次手势的按下点。
    press: Point,
    /// 手势开始前的矩形（八向调整 / 空格移动的基准）。
    origin: Rect,
    /// 空格移动锚点：`Some` 时拖拽改为整体平移。
    space_anchor: Option<Point>,
}

impl Default for SelectionState {
    fn default() -> Self {
        Self {
            phase: SelectionPhase::Idle,
            rect: Rect::default(),
            handle: None,
            aspect: None,
            press: Point::default(),
            origin: Rect::default(),
            space_anchor: None,
        }
    }
}

impl SelectionState {
    pub fn new() -> Self {
        Self::default()
    }

    /// 鼠标按下：在已选中区域的手柄上 → 调整；否则开始新拖拽。
    pub fn press(&mut self, at: Point) {
        self.press = at;
        self.space_anchor = None;
        if matches!(
            self.phase,
            SelectionPhase::Selected | SelectionPhase::Committed
        ) {
            if let Some(handle) = hit_handle(self.rect, at) {
                self.phase = SelectionPhase::Adjusting;
                self.handle = Some(handle);
                self.origin = self.rect;
                return;
            }
        }
        self.phase = SelectionPhase::Pressing;
        self.handle = None;
        self.rect = Rect::drag(at, at);
        self.origin = self.rect;
    }

    pub fn drag(&mut self, to: Point) {
        match self.phase {
            SelectionPhase::Pressing | SelectionPhase::Dragging => {
                self.phase = SelectionPhase::Dragging;
                if let Some(anchor) = self.space_anchor {
                    self.rect = self.origin.translated(to.x - anchor.x, to.y - anchor.y);
                } else {
                    let dragged = Rect::drag(self.press, to);
                    self.rect = match self.aspect {
                        Some(ratio) => lock_aspect_around(dragged, ratio, self.press, dragged),
                        None => dragged,
                    };
                }
            }
            SelectionPhase::Adjusting => self.adjust_to(to),
            _ => {}
        }
    }

    /// 松手：拖拽 → 选中；未移动的单击回到 idle。
    pub fn release(&mut self) {
        match self.phase {
            SelectionPhase::Pressing => {
                self.phase = SelectionPhase::Idle;
                self.rect = Rect::default();
            }
            SelectionPhase::Dragging | SelectionPhase::Adjusting => {
                self.phase = SelectionPhase::Selected;
                self.handle = None;
                self.space_anchor = None;
                self.rect = self.rect.at_least(MIN_SELECTION_SIDE);
            }
            _ => {}
        }
    }

    /// 显式进入八向调整（测试与键盘路径用）。
    pub fn begin_adjust(&mut self, handle: Handle, at: Point) {
        self.origin = self.rect;
        self.press = at;
        self.handle = Some(handle);
        self.phase = SelectionPhase::Adjusting;
    }

    pub fn adjust_to(&mut self, at: Point) {
        if self.phase != SelectionPhase::Adjusting {
            return;
        }
        let handle = self.handle.unwrap_or(Handle::Move);
        if handle == Handle::Move {
            self.rect = self
                .origin
                .translated(at.x - self.press.x, at.y - self.press.y);
            return;
        }
        let moved = move_edges(self.origin, handle, at);
        let adjusted = match self.aspect {
            Some(ratio) => {
                lock_aspect_around(moved, ratio, anchor_point(self.origin, handle), self.origin)
            }
            None => moved,
        };
        self.rect = adjusted.at_least(MIN_SELECTION_SIDE);
    }

    /// 拖拽中按空格：切「移动选区」或切回「新建」。
    pub fn toggle_space_move(&mut self, at: Point) {
        if matches!(
            self.phase,
            SelectionPhase::Pressing | SelectionPhase::Dragging
        ) {
            if self.space_anchor.is_some() {
                self.space_anchor = None;
                self.press = at;
            } else {
                self.space_anchor = Some(at);
                self.origin = self.rect;
            }
        }
    }

    pub fn set_aspect(&mut self, aspect: Option<f64>) {
        self.aspect = match aspect {
            Some(ratio) if ratio > 0.0 && ratio.is_finite() => Some(ratio),
            _ => None,
        };
    }

    pub fn commit(&mut self) -> bool {
        if self.rect.w < MIN_SELECTION_SIDE || self.rect.h < MIN_SELECTION_SIDE {
            return false;
        }
        self.phase = SelectionPhase::Committed;
        true
    }

    /// Esc：取消整次截图。
    pub fn cancel(&mut self) {
        self.phase = SelectionPhase::Cancelled;
        self.handle = None;
        self.space_anchor = None;
    }

    /// 双击已选区域：进入编辑（文字改写）。
    pub fn double_click(&mut self, at: Point) -> bool {
        if !matches!(
            self.phase,
            SelectionPhase::Selected | SelectionPhase::Committed
        ) || !self.rect.contains(at)
        {
            return false;
        }
        self.phase = SelectionPhase::Editing;
        true
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) {
        if matches!(
            self.phase,
            SelectionPhase::Selected | SelectionPhase::Committed | SelectionPhase::Editing
        ) {
            self.rect = self.rect.translated(dx, dy);
        }
    }

    /// ⌘/⌃ + 方向：该边向外扩。
    pub fn expand_edge(&mut self, edge: Edge, delta: f64) {
        let mut next = self.rect;
        match edge {
            Edge::Left => {
                next.x -= delta;
                next.w += delta;
            }
            Edge::Right => next.w += delta,
            Edge::Top => {
                next.y -= delta;
                next.h += delta;
            }
            Edge::Bottom => next.h += delta,
        }
        self.rect = next.at_least(MIN_SELECTION_SIDE);
    }

    /// ⇧ + 方向：该边向内缩（不越过 1pt）。
    pub fn shrink_edge(&mut self, edge: Edge, delta: f64) {
        let mut next = self.rect;
        match edge {
            Edge::Left => {
                let step = delta.min(next.w - MIN_SELECTION_SIDE);
                next.x += step;
                next.w -= step;
            }
            Edge::Right => next.w = (next.w - delta).max(MIN_SELECTION_SIDE),
            Edge::Top => {
                let step = delta.min(next.h - MIN_SELECTION_SIDE);
                next.y += step;
                next.h -= step;
            }
            Edge::Bottom => next.h = (next.h - delta).max(MIN_SELECTION_SIDE),
        }
        self.rect = next;
    }

    /// 最短边 < 40pt 时只画边框（锚点仍可命中）。
    pub fn handle_visible(&self) -> bool {
        self.rect.w.min(self.rect.h) >= SMALL_SELECTION_SIDE
    }
}

/// 命中八向手柄：8pt 半径内的锚点优先，其次整体移动。
pub fn hit_handle(rect: Rect, at: Point) -> Option<Handle> {
    let center = rect.center();
    let anchors = [
        (Handle::TopLeft, rect.origin()),
        (Handle::TopRight, Point::new(rect.max_x(), rect.min_y())),
        (Handle::BottomLeft, Point::new(rect.min_x(), rect.max_y())),
        (Handle::BottomRight, Point::new(rect.max_x(), rect.max_y())),
        (Handle::Left, Point::new(rect.min_x(), center.y)),
        (Handle::Right, Point::new(rect.max_x(), center.y)),
        (Handle::Top, Point::new(center.x, rect.min_y())),
        (Handle::Bottom, Point::new(center.x, rect.max_y())),
    ];
    for (handle, anchor) in anchors {
        if at.distance(anchor) <= HANDLE_ANCHOR {
            return Some(handle);
        }
    }
    if rect.contains(at) {
        Some(Handle::Move)
    } else {
        None
    }
}

/// 手柄对应的固定锚点（对角 / 对边中点）。
fn anchor_point(rect: Rect, handle: Handle) -> Point {
    let center = rect.center();
    match handle {
        Handle::Move => center,
        Handle::TopLeft => Point::new(rect.max_x(), rect.max_y()),
        Handle::TopRight => Point::new(rect.min_x(), rect.max_y()),
        Handle::BottomLeft => Point::new(rect.max_x(), rect.min_y()),
        Handle::BottomRight => Point::new(rect.min_x(), rect.min_y()),
        Handle::Left => Point::new(rect.max_x(), center.y),
        Handle::Right => Point::new(rect.min_x(), center.y),
        Handle::Top => Point::new(center.x, rect.max_y()),
        Handle::Bottom => Point::new(center.x, rect.min_y()),
    }
}

fn move_edges(rect: Rect, handle: Handle, at: Point) -> Rect {
    let (mut left, mut top) = (rect.min_x(), rect.min_y());
    let (mut right, mut bottom) = (rect.max_x(), rect.max_y());
    match handle {
        Handle::Move => {}
        Handle::TopLeft => {
            left = at.x;
            top = at.y;
        }
        Handle::Top => top = at.y,
        Handle::TopRight => {
            right = at.x;
            top = at.y;
        }
        Handle::Left => left = at.x,
        Handle::Right => right = at.x,
        Handle::BottomLeft => {
            left = at.x;
            bottom = at.y;
        }
        Handle::Bottom => bottom = at.y,
        Handle::BottomRight => {
            right = at.x;
            bottom = at.y;
        }
    }
    Rect::new(
        left.min(right),
        top.min(bottom),
        (right - left).abs(),
        (bottom - top).abs(),
    )
}

/// 等比锁：以 `anchor` 相对 `reference` 的位置决定贴哪条边。
fn lock_aspect_around(rect: Rect, ratio: f64, anchor: Point, reference: Rect) -> Rect {
    if !ratio.is_finite() || ratio <= 0.0 {
        return rect;
    }
    let w = rect.w.max(MIN_SELECTION_SIDE);
    let h = (w / ratio).max(MIN_SELECTION_SIDE);
    let keep_left = (anchor.x - reference.min_x()).abs() <= (anchor.x - reference.max_x()).abs();
    let keep_top = (anchor.y - reference.min_y()).abs() <= (anchor.y - reference.max_y()).abs();
    let x = if keep_left { anchor.x } else { anchor.x - w };
    let y = if keep_top { anchor.y } else { anchor.y - h };
    Rect::new(x, y, w, h)
}

#[cfg(test)]
#[path = "tests/selection.rs"]
mod tests;
