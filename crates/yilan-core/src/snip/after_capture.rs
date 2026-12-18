//! 截图 after-capture 纯逻辑（M16.1 / M16.4）：默认确认动作 / 仅复制 × `snip.autoSaveAfterCopy`
//! → 落盘 / 复制 / 历史 / 通知计划；以及「用配置 App 打开」的输入校验。
//!
//! 默认确认（`copy_only=false`）的动作由 `snip.afterCapture.action` 决定：
//! `saveAndCopy`（默认）保存并复制、`saveOnly` 只保存、`copyOnly` 只复制（是否同时保存看
//! `snip.autoSaveAfterCopy`）。显式「仅复制」（⌘⇧C，`copy_only=true`）始终按仅复制口径，
//! 不受 `afterCapture.action` 影响。

/// `snip.afterCapture.action` 的枚举白名单（与 settings2 keys 表一致）。
pub const AFTER_CAPTURE_ACTIONS: &[&str] = &["saveAndCopy", "copyOnly", "saveOnly"];

/// 默认确认（Enter /「完成」/ ⌘F）提交后做什么。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AfterCaptureAction {
    /// 保存文件 + 复制到剪贴板 + 写历史（既有默认行为）。
    #[default]
    SaveAndCopy,
    /// 只复制；`snip.autoSaveAfterCopy` 决定是否同时落盘并写历史。
    CopyOnly,
    /// 只保存文件 + 写历史，不写剪贴板。
    SaveOnly,
}

impl AfterCaptureAction {
    /// 设置值 → 动作；未知值返回 `None`（调用方按默认 `SaveAndCopy` 处理）。
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "saveAndCopy" => Some(Self::SaveAndCopy),
            "copyOnly" => Some(Self::CopyOnly),
            "saveOnly" => Some(Self::SaveOnly),
            _ => None,
        }
    }

    /// 动作 → 设置值（camelCase）。
    pub fn slug(self) -> &'static str {
        match self {
            Self::SaveAndCopy => "saveAndCopy",
            Self::CopyOnly => "copyOnly",
            Self::SaveOnly => "saveOnly",
        }
    }
}

/// 一次提交的执行计划。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommitPlan {
    pub save_file: bool,
    pub copy: bool,
    pub record_history: bool,
    pub notify: bool,
}

/// 把「默认确认动作 / 是否仅复制 / 自动保存开关」折叠成提交计划。
///
/// - `copy_only=true`（⌘⇧C 或「仅复制」按钮）：只复制，`auto_save_after_copy` 决定是否同时落盘；
///   忽略 `action`。
/// - `copy_only=false`：`saveAndCopy` 保存并复制；`saveOnly` 只保存不复制；
///   `copyOnly` 同「仅复制」口径。
pub fn commit_plan(
    action: AfterCaptureAction,
    auto_save_after_copy: bool,
    copy_only: bool,
) -> CommitPlan {
    let copy_only_plan = |save: bool| CommitPlan {
        save_file: save,
        copy: true,
        record_history: save,
        notify: save,
    };
    if copy_only {
        return copy_only_plan(auto_save_after_copy);
    }
    match action {
        AfterCaptureAction::SaveAndCopy => CommitPlan {
            save_file: true,
            copy: true,
            record_history: true,
            notify: true,
        },
        AfterCaptureAction::CopyOnly => copy_only_plan(auto_save_after_copy),
        AfterCaptureAction::SaveOnly => CommitPlan {
            save_file: true,
            copy: false,
            record_history: true,
            notify: true,
        },
    }
}

/// `snip.afterCapture.openWith` 的最大字符数（App 名称 / bundle id）。
pub const OPEN_WITH_MAX_CHARS: usize = 128;

/// 校验「用配置 App 打开」的目标：空（或纯空白）= 未配置；否则必须是 App 名称或 bundle id。
///
/// 拒绝路径分隔符（`/` `\\`）、`..`、前导 `-`、控制字符与 shell 元字符
/// （`; & | ` $ ( ) < > { } [ ] * ? ! # ~ ' " ^` 等）——命令层只用 argv 传参、不经 shell，
/// 这里再挡一层，避免把路径 / 命令注入当成 App 名称。
/// 返回去首尾空白后的值（`None` = 未配置）。
pub fn validate_open_with(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > OPEN_WITH_MAX_CHARS {
        return Err(format!("App 名称过长（最多 {OPEN_WITH_MAX_CHARS} 个字符）"));
    }
    if trimmed.starts_with('-') {
        return Err("App 名称不能以 - 开头".to_string());
    }
    if trimmed == "." || trimmed == ".." || trimmed.contains("..") {
        return Err("App 名称不能包含 ..".to_string());
    }
    if trimmed
        .chars()
        .any(|c| c == '/' || c == '\\' || c.is_control())
    {
        return Err("App 名称不能包含路径分隔符或控制字符".to_string());
    }
    if trimmed.chars().any(is_shell_meta) {
        return Err("App 名称不能包含 shell 元字符".to_string());
    }
    Ok(Some(trimmed.to_string()))
}

/// shell / 通配元字符：argv 直传时本不生效，这里仍按白名单口径拒绝。
fn is_shell_meta(c: char) -> bool {
    matches!(
        c,
        ';' | '&'
            | '|'
            | '`'
            | '$'
            | '('
            | ')'
            | '<'
            | '>'
            | '{'
            | '}'
            | '['
            | ']'
            | '*'
            | '?'
            | '!'
            | '#'
            | '~'
            | '\''
            | '"'
            | '^'
            | '%'
            | '='
    )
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
    const SAVE_ONLY: CommitPlan = CommitPlan {
        save_file: true,
        copy: false,
        record_history: true,
        notify: true,
    };

    #[test]
    fn default_confirm_save_and_copy_is_unchanged() {
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveAndCopy, false, false),
            ALL,
            "默认确认不看 autoSaveAfterCopy"
        );
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveAndCopy, true, false),
            ALL
        );
    }

    #[test]
    fn save_only_action_saves_without_copying() {
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveOnly, false, false),
            SAVE_ONLY,
            "saveOnly：落盘写历史，不写剪贴板"
        );
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveOnly, true, false),
            SAVE_ONLY,
            "saveOnly 不受 autoSaveAfterCopy 影响"
        );
    }

    #[test]
    fn copy_only_action_respects_autosave_setting() {
        assert_eq!(
            commit_plan(AfterCaptureAction::CopyOnly, false, false),
            COPY_ONLY,
            "copyOnly + 未开自动保存：只写剪贴板"
        );
        assert_eq!(
            commit_plan(AfterCaptureAction::CopyOnly, true, false),
            ALL,
            "copyOnly + 开启自动保存：落盘并写历史"
        );
    }

    #[test]
    fn explicit_copy_only_overrides_action() {
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveAndCopy, false, true),
            COPY_ONLY,
            "⌘⇧C 仅复制：旧语义保持"
        );
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveAndCopy, true, true),
            ALL,
            "⌘⇧C + autoSaveAfterCopy：保存并复制"
        );
        assert_eq!(
            commit_plan(AfterCaptureAction::SaveOnly, false, true),
            COPY_ONLY,
            "显式仅复制优先于 saveOnly 动作"
        );
        assert_eq!(commit_plan(AfterCaptureAction::CopyOnly, true, true), ALL);
    }

    #[test]
    fn action_slugs_round_trip() {
        for slug in AFTER_CAPTURE_ACTIONS {
            let action = AfterCaptureAction::from_slug(slug).expect("白名单内");
            assert_eq!(action.slug(), *slug);
        }
        assert_eq!(AfterCaptureAction::from_slug("nope"), None);
        assert_eq!(
            AfterCaptureAction::default(),
            AfterCaptureAction::SaveAndCopy
        );
    }

    #[test]
    fn open_with_empty_means_unconfigured() {
        assert_eq!(validate_open_with(""), Ok(None));
        assert_eq!(validate_open_with("   \t\n"), Ok(None));
    }

    #[test]
    fn open_with_accepts_bundle_id_and_app_name() {
        assert_eq!(
            validate_open_with("  com.apple.Preview  "),
            Ok(Some("com.apple.Preview".to_string()))
        );
        assert_eq!(
            validate_open_with("Visual Studio Code"),
            Ok(Some("Visual Studio Code".to_string()))
        );
        assert_eq!(validate_open_with("预览"), Ok(Some("预览".to_string())));
        assert_eq!(
            validate_open_with("Pixelmator Pro"),
            Ok(Some("Pixelmator Pro".to_string()))
        );
    }

    #[test]
    fn open_with_rejects_paths_and_shell_metacharacters() {
        for bad in [
            "/Applications/Preview.app",
            "Applications\\Preview.app",
            "Preview; rm -rf ~",
            "Preview && open",
            "Preview | cat",
            "$(whoami)",
            "`whoami`",
            "Preview > out",
            "Preview < in",
            "Preview 'x'",
            "Preview \"x\"",
            "Preview*",
            "Preview?",
            "Preview#1",
            "~/Applications/Preview",
            "--args",
            "..",
            "Preview\nrm",
        ] {
            assert!(validate_open_with(bad).is_err(), "应拒绝：{bad:?}");
        }
    }

    #[test]
    fn open_with_rejects_overlong_names() {
        let name = "a".repeat(OPEN_WITH_MAX_CHARS + 1);
        assert!(validate_open_with(&name).is_err());
        let name = "a".repeat(OPEN_WITH_MAX_CHARS);
        assert_eq!(validate_open_with(&name), Ok(Some(name)));
    }
}
