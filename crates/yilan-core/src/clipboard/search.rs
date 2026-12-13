//! 模糊搜索：SQL LIKE 转义 + 两段式打分。
//!
//! 分档：完全相同 1000 > 前缀 800 > 子串 600 - 偏移 > 顺序子序列 300 - 跳字数，
//! 同档加 max(0, 50 - 目标长度)；同分保持入参顺序（收藏优先 + 时间倒序）。

use crate::clipboard::model::{ClipRow, ClipStack};

/// LIKE 元字符转义（配合 ESCAPE 子句）。
pub fn escape_like(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for ch in query.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            other => out.push(other),
        }
    }
    out
}

/// 候选预筛用的 LIKE 模式。
pub fn like_pattern(query: &str) -> String {
    format!("%{}%", escape_like(query))
}

/// 单目标打分；空查询或空目标返回 None。
pub fn score(query: &str, target: &str) -> Option<i64> {
    let query = query.to_lowercase();
    let query = query.trim();
    if query.is_empty() || target.trim().is_empty() {
        return None;
    }
    let target = target.to_lowercase();
    let bonus = (50i64 - target.chars().count() as i64).max(0);

    if target == query {
        return Some(1000 + bonus);
    }
    if target.starts_with(query) {
        return Some(800 + bonus);
    }
    if let Some(offset) = target.find(query) {
        let offset = target[..offset].chars().count() as i64;
        return Some(600 - offset + bonus);
    }
    subsequence_score(query, &target).map(|skipped| 300 - skipped + bonus)
}

/// 顺序子序列：query 的字符按序出现在 target 中，代价是跳过的字符数。
fn subsequence_score(query: &str, target: &str) -> Option<i64> {
    let mut chars = target.chars().enumerate();
    let mut next_expected = 0usize;
    let mut skipped = 0i64;
    for want in query.chars() {
        loop {
            let (index, got) = chars.next()?;
            if got == want {
                skipped += (index - next_expected) as i64;
                next_expected = index + 1;
                break;
            }
        }
    }
    Some(skipped)
}

/// 三处目标取最高分：摘要、正文前 500 字、来源 App 名。
pub fn best_score(
    query: &str,
    preview: &str,
    text: Option<&str>,
    app: Option<&str>,
) -> Option<i64> {
    let text_prefix: String = text.unwrap_or("").chars().take(500).collect();
    let candidates = [preview, text_prefix.as_str(), app.unwrap_or("")];
    candidates
        .iter()
        .filter_map(|target| score(query, target))
        .max()
}

/// 对入参（已按收藏优先 + 时间倒序排好）稳定排序；同分保持原序。
pub fn rank_rows(query: &str, rows: Vec<ClipRow>) -> Vec<ClipRow> {
    let query = query.trim();
    if query.is_empty() {
        return rows;
    }
    let mut scored: Vec<(i64, usize, ClipRow)> = rows
        .into_iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let value = best_score(
                query,
                &row.preview,
                row.text.as_deref(),
                row.source_app_name.as_deref(),
            )?;
            Some((value, index, row))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, row)| row).collect()
}

/// 栈快照的简单构造（供命令层复用）。
pub fn stack_of(ordered_ids: Vec<String>) -> ClipStack {
    let total = ordered_ids.len() as i64;
    ClipStack { ordered_ids, total }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::model::ClipKind;

    fn row(id: &str, preview: &str, text: &str, app: &str, pinned: bool, created: f64) -> ClipRow {
        ClipRow {
            id: id.to_string(),
            kind: ClipKind::Text,
            text: Some(text.to_string()),
            preview: preview.to_string(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: id.to_string(),
            source_bundle_id: None,
            source_app_name: Some(app.to_string()),
            copy_count: 1,
            is_pinned: pinned,
            created_at: created,
            pinned_at: None,
            stack_position: None,
            truncated: false,
        }
    }

    #[test]
    fn like_metacharacters_are_escaped() {
        assert_eq!(escape_like("100%_ok\\"), "100\\%\\_ok\\\\");
        assert_eq!(like_pattern("a_b"), "%a\\_b%");
        assert_eq!(escape_like("普通文本"), "普通文本");
    }

    #[test]
    fn score_tiers_follow_spec() {
        let exact = score("hello", "hello").unwrap();
        let prefix = score("hel", "hello").unwrap();
        let contains = score("ell", "hello").unwrap();
        let subsequence = score("hlo", "hello").unwrap();
        assert!(exact > prefix && prefix > contains && contains > subsequence);
        assert_eq!(score("hello", "hello"), Some(1000 + 45));
        assert_eq!(score("hlo", "hello"), Some(300 - 2 + 45));
        assert_eq!(score("", "hello"), None);
        assert_eq!(score("zzz", "hello"), None);
    }

    #[test]
    fn ranking_is_stable_for_equal_scores() {
        let rows = vec![
            row("a", "same", "body", "Terminal", true, 10.0),
            row("b", "same", "body", "Terminal", false, 9.0),
            row("c", "other", "body", "Notes", false, 8.0),
        ];
        let ranked = rank_rows("same", rows);
        assert_eq!(
            ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        // 空查询原样返回
        let rows = vec![row("x", "a", "a", "A", false, 1.0)];
        assert_eq!(rank_rows("  ", rows)[0].id, "x");
    }

    #[test]
    fn best_score_checks_app_and_text() {
        let value = best_score("term", "random", Some("body"), Some("Terminal")).unwrap();
        assert_eq!(value, 800 + 42);
        assert!(best_score("body", "random", Some("body content"), None).is_some());
    }
}
