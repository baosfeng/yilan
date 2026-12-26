//! 撤销栈：整表快照 + redoable + 100 步上限 + 分组合并。
//!
//! 语义冻结（契约 §1.7）：`add` / `remove_at` / `replace_at` 各记一步；
//! 拖拽用 `begin_interactive_edit` + `replace_transiently`（瞬态不进历史）；
//! 滚轮用 `replace_grouped` 把同组连续写入合并成一步；`clear` 不可撤销。

use crate::snip::annotation::Annotation;

/// 历史深度上限。
pub const MAX_HISTORY: usize = 100;

#[derive(Clone, Debug, Default)]
pub struct AnnotationStack {
    annotations: Vec<Annotation>,
    /// 被撤销掉的那一版，供 redo 取回。
    redoable: Option<Vec<Annotation>>,
    /// 每步**之前**的整表快照。
    history: Vec<Vec<Annotation>>,
    active_group: Option<String>,
}

impl AnnotationStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn len(&self) -> usize {
        self.annotations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.annotations.is_empty()
    }

    pub fn history_depth(&self) -> usize {
        self.history.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        self.redoable.is_some()
    }

    pub fn active_group(&self) -> Option<&str> {
        self.active_group.as_deref()
    }

    fn record(&mut self) {
        self.history.push(self.annotations.clone());
        if self.history.len() > MAX_HISTORY {
            self.history.remove(0);
        }
        self.redoable = None;
        self.active_group = None;
    }

    pub fn add(&mut self, annotation: Annotation) {
        self.record();
        self.annotations.push(annotation);
    }

    pub fn remove_at(&mut self, index: usize) -> Option<Annotation> {
        if index >= self.annotations.len() {
            return None;
        }
        self.record();
        Some(self.annotations.remove(index))
    }

    pub fn replace_at(&mut self, index: usize, annotation: Annotation) {
        if index >= self.annotations.len() {
            return;
        }
        self.record();
        self.annotations[index] = annotation;
    }

    /// 瞬态写入：不记历史，拖拽过程中每帧调用。
    pub fn replace_transiently(&mut self, index: usize, annotation: Annotation) {
        if let Some(slot) = self.annotations.get_mut(index) {
            *slot = annotation;
        }
    }

    /// 拖拽开始：整段交互只记一步。
    pub fn begin_interactive_edit(&mut self) {
        self.record();
    }

    /// 同组连续写入合并成一步；换组即开新步。
    pub fn replace_grouped(&mut self, group: &str, index: usize, annotation: Annotation) {
        if index >= self.annotations.len() {
            return;
        }
        if self.active_group.as_deref() != Some(group) {
            self.record();
            self.active_group = Some(group.to_string());
        }
        self.annotations[index] = annotation;
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.history.pop() else {
            return false;
        };
        self.redoable = Some(std::mem::replace(&mut self.annotations, previous));
        self.active_group = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redoable.take() else {
            return false;
        };
        self.history
            .push(std::mem::replace(&mut self.annotations, next));
        if self.history.len() > MAX_HISTORY {
            self.history.remove(0);
        }
        self.active_group = None;
        true
    }

    /// ⌘⌫（或按钮确认）：清空全部标注，历史与 redo 一并丢弃（不可恢复）。
    pub fn clear(&mut self) {
        self.annotations.clear();
        self.history.clear();
        self.redoable = None;
        self.active_group = None;
    }

    /// 整表替换（例如 OCR / 导入），记一步。
    pub fn set_annotations(&mut self, next: Vec<Annotation>) {
        self.record();
        self.annotations = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snip::annotation::AnnotationKind;
    use crate::snip::geometry::Point;

    fn ann(id: u64) -> Annotation {
        Annotation::new(
            id,
            AnnotationKind::Rectangle,
            Point::new(0.0, 0.0),
            Point::new(10.0, 10.0),
        )
    }

    fn ids(stack: &AnnotationStack) -> Vec<u64> {
        stack.annotations().iter().map(|a| a.id).collect()
    }

    #[test]
    fn add_undo_redo_are_symmetric() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        stack.add(ann(2));
        assert_eq!(ids(&stack), vec![1, 2]);

        assert!(stack.undo());
        assert_eq!(ids(&stack), vec![1]);
        assert!(stack.can_redo());

        assert!(stack.redo());
        assert_eq!(ids(&stack), vec![1, 2]);
        assert!(!stack.can_redo());
    }

    #[test]
    fn thirty_wheel_steps_count_as_one_undo() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        let mut width = 3.0;
        for _ in 0..30 {
            let mut next = ann(1);
            width *= 1.07;
            next.style.line_width = width;
            stack.replace_grouped("wheel", 0, next);
        }
        assert_eq!(stack.history_depth(), 2); // add 一步 + 整段滚轮一步
        assert!(stack.undo());
        assert_eq!(stack.annotations()[0].style.line_width, 3.0);
        assert_eq!(stack.history_depth(), 1);
    }

    #[test]
    fn changing_group_starts_a_new_step() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        for step in 0..3 {
            let mut next = ann(1);
            next.z = step;
            stack.replace_grouped("wheel", 0, next);
        }
        for step in 0..3 {
            let mut next = ann(1);
            next.z = step + 10;
            stack.replace_grouped("drag", 0, next);
        }
        assert_eq!(stack.history_depth(), 3); // add + wheel + drag
        assert!(stack.undo());
        assert_eq!(stack.annotations()[0].z, 2); // 退回 drag 前的状态
    }

    #[test]
    fn transient_edits_never_enter_history() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        stack.begin_interactive_edit();
        for step in 0..20 {
            let mut next = ann(1);
            next.style.line_width = f64::from(step);
            stack.replace_transiently(0, next);
        }
        assert_eq!(stack.history_depth(), 2);
        assert!(stack.undo());
        assert_eq!(stack.annotations()[0].style.line_width, 3.0);
    }

    #[test]
    fn new_operation_after_undo_clears_redo() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        stack.add(ann(2));
        assert!(stack.undo());
        assert!(stack.can_redo());

        stack.add(ann(3));
        assert!(!stack.can_redo());
        assert_eq!(ids(&stack), vec![1, 3]);
    }

    #[test]
    fn history_cap_drops_oldest_step() {
        let mut stack = AnnotationStack::new();
        for id in 1..=105 {
            stack.add(ann(id));
        }
        assert_eq!(stack.history_depth(), MAX_HISTORY);
        for _ in 0..MAX_HISTORY {
            assert!(stack.undo());
        }
        // 只能退回第 6 次 add 之前：前 5 条仍在
        assert_eq!(ids(&stack), vec![1, 2, 3, 4, 5]);
        assert!(!stack.can_undo());
    }

    #[test]
    fn clear_wipes_history_and_redo() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        stack.add(ann(2));
        assert!(stack.undo());
        stack.clear();
        assert!(stack.is_empty());
        assert!(!stack.can_undo());
        assert!(!stack.can_redo());
        assert_eq!(stack.history_depth(), 0);
    }

    #[test]
    fn out_of_range_edits_do_not_record() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        let depth = stack.history_depth();
        assert_eq!(stack.remove_at(9), None);
        stack.replace_at(9, ann(2));
        stack.replace_grouped("wheel", 9, ann(2));
        stack.replace_transiently(9, ann(2));
        assert_eq!(stack.history_depth(), depth);
        assert_eq!(ids(&stack), vec![1]);
    }

    #[test]
    fn remove_and_replace_are_undoable() {
        let mut stack = AnnotationStack::new();
        stack.add(ann(1));
        stack.add(ann(2));
        assert_eq!(stack.remove_at(0).map(|a| a.id), Some(1));
        assert_eq!(ids(&stack), vec![2]);
        assert!(stack.undo());
        assert_eq!(ids(&stack), vec![1, 2]);

        stack.replace_at(0, ann(7));
        assert_eq!(ids(&stack), vec![7, 2]);
        assert!(stack.undo());
        assert_eq!(ids(&stack), vec![1, 2]);
    }

    #[test]
    fn redo_is_single_step_matching_contract() {
        let mut stack = AnnotationStack::new();
        for id in 1..=3 {
            stack.add(ann(id));
        }
        assert!(stack.undo());
        assert!(stack.undo());
        assert_eq!(ids(&stack), vec![1]);
        assert!(stack.redo());
        assert_eq!(ids(&stack), vec![1, 2]);
        // 契约里 redoable 只有「被撤销那一版」：重做是一次性的
        assert!(!stack.redo());
        assert_eq!(stack.history_depth(), 2);
    }
}
