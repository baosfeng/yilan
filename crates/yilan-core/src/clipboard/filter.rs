//! 按内容忽略（M16.2 · G4）：采集前用用户配置的正则匹配文本正文。
//!
//! 口径与 Maccy 相同：逐条按顺序编译，默认区分大小写（要忽略大小写写 `(?i)`）；
//! 空模式或非法正则直接跳过、不 panic；命中任一条即忽略整条。

use regex::Regex;

/// 文本正文是否命中任一忽略正则；非法正则跳过，不阻断其它规则。
pub fn matches_ignored(text: &str, patterns: &[String]) -> bool {
    if text.is_empty() {
        return false;
    }
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return false;
        }
        Regex::new(pattern)
            .map(|regex| regex.is_match(text))
            .unwrap_or(false)
    })
}

/// 单条模式是否可编译且非空（设置页添加前校验用）。
pub fn pattern_is_valid(pattern: &str) -> bool {
    !pattern.trim().is_empty() && Regex::new(pattern).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patterns(list: &[&str]) -> Vec<String> {
        list.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn matches_hit_skips_invalid_and_ignores_normal_text() {
        let rules = patterns(&[r"^[0-9]{4}(-[0-9]{4}){3}$", "(", r"(?i)secret"]);
        assert!(matches_ignored("1234-5678-9012-3456", &rules));
        assert!(matches_ignored("my SECRET token", &rules));
        assert!(!matches_ignored("hello world", &rules));
        // 默认区分大小写。
        assert!(!matches_ignored("my secret token", &patterns(&["SECRET"])));
        // 只有非法正则也不 panic、不误伤。
        assert!(!matches_ignored("anything", &patterns(&["("])));
        // 空模式跳过。
        assert!(!matches_ignored("anything", &patterns(&["", "   "])));
        assert!(!matches_ignored("", &rules));
        assert!(pattern_is_valid("^abc$"));
        assert!(!pattern_is_valid("("));
        assert!(!pattern_is_valid("  "));
    }
}
