//! 截图 after-capture 纯逻辑（M16.1）：默认确认 / 仅复制 × `snip.autoSaveAfterCopy` → 落盘/复制/历史/通知计划。
//!
//! 默认确认（`copy_only=false`）始终保存并复制，不受 `autoSaveAfterCopy` 影响；
//! 仅复制（`copy_only=true`）时该开关才决定是否同时落盘并写历史。

/// 一次提交的执行计划。`copy` 恒为 true：两条路径都会写剪贴板。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommitPlan {
    pub save_file: bool,
    pub copy: bool,
    pub record_history: bool,
    pub notify: bool,
}

/// 把「是否仅复制」与设置开关折叠成提交计划。
pub fn commit_plan(copy_only: bool, auto_save_after_copy: bool) -> CommitPlan {
    let save_file = !copy_only || auto_save_after_copy;
    CommitPlan {
        save_file,
        copy: true,
        record_history: save_file,
        notify: save_file,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: CommitPlan = CommitPlan {
        save_file: true,
        copy: true,
        record_history: true,
        notify: true,
    };
    const COPY_ONLY: CommitPlan = CommitPlan {
        save_file: false,
        copy: true,
        record_history: false,
        notify: false,
    };

    #[test]
    fn default_confirm_always_saves_copies_and_records_history() {
        assert_eq!(
            commit_plan(false, false),
            ALL,
            "默认确认不看 autoSaveAfterCopy"
        );
        assert_eq!(commit_plan(false, true), ALL);
    }

    #[test]
    fn copy_only_respects_autosave_setting() {
        assert_eq!(
            commit_plan(true, false),
            COPY_ONLY,
            "仅复制且默认关闭：只写剪贴板"
        );
        assert_eq!(commit_plan(true, true), ALL, "仅复制 + 开启：落盘并写历史");
    }
}
