//! 实例 id / slug / 凭据键解析（纯函数，不做任何 env IO）。
//!
//! 实例 id = `kindID`（默认实例）或 `kindID::slug`（命名实例）；凭据键、启用键、
//! 提醒状态键全部按实例 id 走，因此多实例不需要改状态机。

/// slug 最大长度（`^[a-z0-9][a-z0-9-]{0,23}$`）。
pub const SLUG_MAX_LEN: usize = 24;
/// 实例 id 分隔符。
pub const SLUG_SEPARATOR: &str = "::";

/// slug 校验失败原因（文案可直接给用户）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlugError {
    /// 空 slug。
    Empty,
    /// 超过 24 字符。
    TooLong,
    /// 首字符必须是字母或数字。
    LeadingChar,
    /// 只允许小写字母、数字、连字符。
    IllegalChar,
}

impl SlugError {
    pub fn message(self) -> &'static str {
        match self {
            SlugError::Empty => "实例标识不能为空",
            SlugError::TooLong => "实例标识最多 24 个字符",
            SlugError::LeadingChar => "实例标识需以字母或数字开头",
            SlugError::IllegalChar => "实例标识只能包含小写字母、数字和连字符",
        }
    }
}

/// 校验实例 slug。
pub fn validate_slug(slug: &str) -> Result<(), SlugError> {
    if slug.is_empty() {
        return Err(SlugError::Empty);
    }
    if slug.len() > SLUG_MAX_LEN {
        return Err(SlugError::TooLong);
    }
    let mut chars = slug.chars();
    let first = chars.next().expect("非空已校验");
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return Err(SlugError::LeadingChar);
    }
    for ch in chars {
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-') {
            return Err(SlugError::IllegalChar);
        }
    }
    Ok(())
}

/// 构造实例 id（`None` / 空 slug → 默认实例）。
pub fn instance_id(kind: &str, slug: Option<&str>) -> String {
    match slug.filter(|slug| !slug.is_empty()) {
        Some(slug) => format!("{kind}{SLUG_SEPARATOR}{slug}"),
        None => kind.to_string(),
    }
}

/// 解析实例 id（slug 非法视为整体非法，返回 `None`）。
pub fn split_instance_id(id: &str) -> Option<(&str, Option<&str>)> {
    match id.split_once(SLUG_SEPARATOR) {
        Some((kind, slug)) if !kind.is_empty() && validate_slug(slug).is_ok() => {
            Some((kind, Some(slug)))
        }
        Some(_) => None,
        None if !id.is_empty() => Some((id, None)),
        None => None,
    }
}

/// 是否默认实例。
pub fn is_default_instance(id: &str) -> bool {
    split_instance_id(id).is_some_and(|(_, slug)| slug.is_none())
}

/// kind → 环境变量里的片段（`opencode-go` → `OPENCODE_GO`）。
pub fn env_kind_token(kind: &str) -> String {
    kind.to_ascii_uppercase().replace('-', "_")
}

/// 厂商原生环境变量键（只有这四家声明了原生名）。
fn native_env_key(kind: &str) -> Option<&'static str> {
    match kind {
        "deepseek" => Some("DEEPSEEK_API_KEY"),
        "moonshot" => Some("MOONSHOT_API_KEY"),
        "openrouter" => Some("OPENROUTER_API_KEY"),
        "ollama" => Some("OLLAMA_API_KEY"),
        _ => None,
    }
}

/// 凭据环境变量键，按优先级从高到低。
///
/// - 默认实例：原生键（若有）→ `BILLING_<KIND>_API_KEY`；
/// - 命名实例：原生键插入 slug（`DEEPSEEK_API_KEY` + `work` → `DEEPSEEK_WORK_API_KEY`）
///   → `BILLING_<KIND>_<SLUG>_API_KEY`；
/// - `opencode-go` 额外保留旧连字符键做兼容。
pub fn env_keys(kind: &str, slug: Option<&str>) -> Vec<String> {
    let billing = format!("BILLING_{}", env_kind_token(kind));
    match slug.filter(|slug| !slug.is_empty()) {
        None => {
            let mut keys = Vec::new();
            if let Some(native) = native_env_key(kind) {
                keys.push(native.to_string());
            }
            keys.push(format!("{billing}_API_KEY"));
            if kind == "opencode-go" {
                keys.push("BILLING_OPENCODE-GO_API_KEY".to_string());
            }
            keys
        }
        Some(slug) => {
            let upper = slug.to_ascii_uppercase().replace('-', "_");
            let mut keys = Vec::new();
            if let Some(native) = native_env_key(kind) {
                let stem = native.strip_suffix("_API_KEY").unwrap_or(native);
                keys.push(format!("{stem}_{upper}_API_KEY"));
            }
            keys.push(format!("{billing}_{upper}_API_KEY"));
            keys
        }
    }
}

/// 按优先级解析环境变量凭据，返回 `(命中的键, 值)`；空值视为未配置继续往下找。
pub fn resolve_env_credential<F>(
    kind: &str,
    slug: Option<&str>,
    lookup: F,
) -> Option<(String, String)>
where
    F: Fn(&str) -> Option<String>,
{
    for key in env_keys(kind, slug) {
        if let Some(raw) = lookup(&key) {
            let value = raw.trim();
            if !value.is_empty() {
                return Some((key, value.to_string()));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_rules() {
        assert!(validate_slug("work").is_ok());
        assert!(validate_slug("a1-b2").is_ok());
        assert!(validate_slug(&"a".repeat(SLUG_MAX_LEN)).is_ok());
        assert_eq!(validate_slug(""), Err(SlugError::Empty));
        assert_eq!(validate_slug("Work"), Err(SlugError::LeadingChar));
        assert_eq!(validate_slug("-work"), Err(SlugError::LeadingChar));
        assert_eq!(validate_slug("a_b"), Err(SlugError::IllegalChar));
        assert_eq!(validate_slug("a b"), Err(SlugError::IllegalChar));
        assert_eq!(
            validate_slug(&"a".repeat(SLUG_MAX_LEN + 1)),
            Err(SlugError::TooLong)
        );
    }

    #[test]
    fn instance_id_roundtrip() {
        assert_eq!(instance_id("claude", None), "claude");
        assert_eq!(instance_id("claude", Some("work")), "claude::work");
        assert_eq!(split_instance_id("claude"), Some(("claude", None)));
        assert_eq!(
            split_instance_id("claude::work"),
            Some(("claude", Some("work")))
        );
        assert_eq!(split_instance_id("claude::Work"), None);
        assert_eq!(split_instance_id("::work"), None);
        assert_eq!(split_instance_id(""), None);
        assert!(is_default_instance("claude"));
        assert!(!is_default_instance("claude::work"));
    }

    #[test]
    fn kind_token_replaces_hyphen() {
        assert_eq!(env_kind_token("opencode-go"), "OPENCODE_GO");
        assert_eq!(env_kind_token("open-design"), "OPEN_DESIGN");
        assert_eq!(env_kind_token("claude"), "CLAUDE");
    }

    #[test]
    fn env_keys_for_default_instance() {
        assert_eq!(env_keys("claude", None), vec!["BILLING_CLAUDE_API_KEY"]);
        assert_eq!(
            env_keys("deepseek", None),
            vec!["DEEPSEEK_API_KEY", "BILLING_DEEPSEEK_API_KEY"]
        );
        assert_eq!(
            env_keys("opencode-go", None),
            vec!["BILLING_OPENCODE_GO_API_KEY", "BILLING_OPENCODE-GO_API_KEY"]
        );
    }

    #[test]
    fn env_keys_for_named_instance() {
        assert_eq!(
            env_keys("deepseek", Some("work")),
            vec!["DEEPSEEK_WORK_API_KEY", "BILLING_DEEPSEEK_WORK_API_KEY"]
        );
        assert_eq!(
            env_keys("claude", Some("work")),
            vec!["BILLING_CLAUDE_WORK_API_KEY"]
        );
        assert_eq!(
            env_keys("open-design", Some("team-1")),
            vec!["BILLING_OPEN_DESIGN_TEAM_1_API_KEY"]
        );
    }

    #[test]
    fn resolve_prefers_first_non_empty() {
        let hit = resolve_env_credential("deepseek", None, |key| match key {
            "DEEPSEEK_API_KEY" => Some("  sk-deepseek  ".to_string()),
            "BILLING_DEEPSEEK_API_KEY" => Some("sk-billing".to_string()),
            _ => None,
        });
        assert_eq!(
            hit,
            Some(("DEEPSEEK_API_KEY".to_string(), "sk-deepseek".to_string()))
        );
    }

    #[test]
    fn resolve_skips_blank_values() {
        let hit = resolve_env_credential("claude", None, |key| match key {
            "BILLING_CLAUDE_API_KEY" => Some("   ".to_string()),
            _ => None,
        });
        assert_eq!(hit, None);
    }
}
