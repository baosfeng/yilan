//! 搜索：SQL LIKE 转义 + 四种模式（混合 / 精确 / 模糊 / 正则）。
//!
//! 模糊分档不变：完全相同 1000 > 前缀 800 > 子串 600 - 偏移 > 顺序子序列 300 - 跳字数，
//! 同档加 max(0, 50 - 目标长度)；同分保持入参顺序（收藏优先 + 时间倒序）。
//!
//! 模式口径（M12.2）：
//! - `exact`：大小写不敏感全等，摘要 / 正文 / 来源 App 任一命中；
//! - `fuzzy`：上面的分档打分（正文只取前 500 字，避免中文短查询假命中长文本）；
//! - `regex`：大小写不敏感正则，命中即保留，顺序沿用入参；非法正则返回 `Invalid`，不 panic；
//! - `mixed`（默认，等同 M3 行为）：模糊 ∪ 正则；正则非法时退化为纯模糊，不报错
//!   （用户可能只是输入了 `(` 这类普通字符，搜索不该因此变红）。

use std::collections::HashSet;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use crate::clipboard::model::{ClipRow, ClipStack};

/// 搜索模式；未知值归一为 `mixed`（与「未知 kind 归一 all」同口径）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    Exact,
    Fuzzy,
    Regex,
    #[default]
    Mixed,
}

impl SearchMode {
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "exact" => Self::Exact,
            "fuzzy" => Self::Fuzzy,
            "regex" | "regexp" => Self::Regex,
            _ => Self::Mixed,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Fuzzy => "fuzzy",
            Self::Regex => "regex",
            Self::Mixed => "mixed",
        }
    }

    /// 快捷键循环：混合 → 精确 → 模糊 → 正则 → 混合。
    pub fn next(self) -> Self {
        match self {
            Self::Mixed => Self::Exact,
            Self::Exact => Self::Fuzzy,
            Self::Fuzzy => Self::Regex,
            Self::Regex => Self::Mixed,
        }
    }
}

/// 搜索失败（目前只有正则编译失败一种，UI 显示红框提示）。
#[derive(Clone, Debug, PartialEq)]
pub enum SearchError {
    InvalidRegex(String),
}

impl SearchError {
    pub fn message(&self) -> String {
        match self {
            Self::InvalidRegex(detail) => format!("正则表达式无效：{detail}"),
        }
    }
}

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
    ocr: Option<&str>,
) -> Option<i64> {
    let text_prefix: String = text.unwrap_or("").chars().take(500).collect();
    let ocr_prefix: String = ocr.unwrap_or("").chars().take(500).collect();
    let candidates = [
        preview,
        text_prefix.as_str(),
        app.unwrap_or(""),
        ocr_prefix.as_str(),
    ];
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
                row.ocr_text.as_deref(),
            )?;
            Some((value, index, row))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, row)| row).collect()
}

/// 四种模式统一入口：命中行按评分（模糊）或入参顺序（精确/正则）返回。
pub fn search(
    query: &str,
    mode: SearchMode,
    rows: Vec<ClipRow>,
) -> Result<Vec<ClipRow>, SearchError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(rows);
    }
    match mode {
        SearchMode::Exact => {
            let needle = query.to_lowercase();
            Ok(rows
                .into_iter()
                .filter(|row| {
                    targets(row).iter().any(|target| {
                        !target.trim().is_empty() && target.trim().to_lowercase() == needle
                    })
                })
                .collect())
        }
        SearchMode::Fuzzy => Ok(rank_rows(query, rows)),
        SearchMode::Regex => {
            let regex = compile(query)?;
            Ok(rows
                .into_iter()
                .filter(|row| regex_hit(row, &regex))
                .collect())
        }
        SearchMode::Mixed => {
            let regex = compile(query).ok();
            let ranked = rank_rows(query, rows.clone());
            let seen: HashSet<String> = ranked.iter().map(|row| row.id.clone()).collect();
            let mut out = ranked;
            if let Some(regex) = regex {
                for row in rows {
                    if seen.contains(&row.id) || !regex_hit(&row, &regex) {
                        continue;
                    }
                    out.push(row);
                }
            }
            Ok(out)
        }
    }
}

/// 精确 / 正则看全文（摘要 + 完整正文 + 来源 App + OCR 文本）；模糊仍只看前 500 字。
fn targets(row: &ClipRow) -> [&str; 4] {
    [
        row.preview.as_str(),
        row.text.as_deref().unwrap_or(""),
        row.source_app_name.as_deref().unwrap_or(""),
        row.ocr_text.as_deref().unwrap_or(""),
    ]
}

fn compile(pattern: &str) -> Result<Regex, SearchError> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .map_err(|err| SearchError::InvalidRegex(err.to_string()))
}

fn regex_hit(row: &ClipRow, regex: &Regex) -> bool {
    targets(row)
        .iter()
        .any(|target| !target.is_empty() && regex.is_match(target))
}

/// 搜索命中高亮（M16.2 · G5）：返回 `preview` 上的 Unicode 标量区间 `[start, end)`。
///
/// - exact：预览整串（trim 后）大小写不敏感全等 → 整串范围，否则空；
/// - regex / mixed：`find_iter` 的全部命中；非法正则 → 空；
/// - fuzzy（以及 mixed 的模糊命中部分）：不伪造位置，留空。
pub fn highlight_ranges(query: &str, mode: SearchMode, preview: &str) -> Vec<[u32; 2]> {
    let query = query.trim();
    if query.is_empty() || preview.is_empty() {
        return Vec::new();
    }
    match mode {
        SearchMode::Exact => {
            if preview.trim().to_lowercase() == query.to_lowercase() {
                vec![[0, preview.chars().count() as u32]]
            } else {
                Vec::new()
            }
        }
        SearchMode::Regex | SearchMode::Mixed => match compile(query) {
            Ok(regex) => regex
                .find_iter(preview)
                .filter(|hit| !hit.is_empty())
                .map(|hit| {
                    let start = preview[..hit.start()].chars().count() as u32;
                    let end = start + hit.as_str().chars().count() as u32;
                    [start, end]
                })
                .collect(),
            Err(_) => Vec::new(),
        },
        SearchMode::Fuzzy => Vec::new(),
    }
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
            rtf: None,
            html: None,
            rtf_dropped: false,
            ocr_text: None,
            ocr_state: crate::clipboard::model::OcrState::None,
            is_secret: false,
            sort_order: None,
            edited_at: None,
            tags: Vec::new(),
            collection_ids: Vec::new(),
        }
    }

    /// 四种模式共用的输入：链接 / 含链接的长句 / 普通文本 / 大写。
    fn sample() -> Vec<ClipRow> {
        vec![
            row(
                "link",
                "https://github.com/yilan/app",
                "https://github.com/yilan/app",
                "Safari",
                true,
                40.0,
            ),
            row(
                "prose",
                "见 https://example.com 结尾",
                "见 https://example.com 结尾",
                "Notes",
                false,
                30.0,
            ),
            row(
                "hello",
                "hello world",
                "hello world",
                "Terminal",
                false,
                20.0,
            ),
            row("upper", "HELLO", "HELLO", "Notes", false, 10.0),
        ]
    }

    fn ids(rows: &[ClipRow]) -> Vec<&str> {
        rows.iter().map(|row| row.id.as_str()).collect()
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
        assert_eq!(ids(&ranked), ["a", "b"]);
        // 空查询原样返回
        let rows = vec![row("x", "a", "a", "A", false, 1.0)];
        assert_eq!(rank_rows("  ", rows)[0].id, "x");
    }

    #[test]
    fn best_score_checks_app_and_text() {
        let value = best_score("term", "random", Some("body"), Some("Terminal"), None).unwrap();
        assert_eq!(value, 800 + 42);
        assert!(best_score("body", "random", Some("body content"), None, None).is_some());
    }

    fn ocr_row(id: &str, ocr: Option<&str>) -> ClipRow {
        let mut item = row(id, "image.png", "", "Preview", false, 1.0);
        item.kind = ClipKind::Image;
        item.text = None;
        item.ocr_text = ocr.map(str::to_string);
        item
    }

    #[test]
    fn ocr_text_is_searchable_in_every_mode() {
        let rows = vec![
            ocr_row("cn", Some("发票 INV-2026 金额 ¥128")),
            ocr_row("en", Some("Invoice Number 42")),
            ocr_row("none", None),
            ocr_row("blank", Some("   ")),
        ];
        let hits = search("发票", SearchMode::Mixed, rows.clone()).unwrap();
        assert_eq!(ids(&hits), ["cn"]);
        let hits = search("invoice", SearchMode::Fuzzy, rows.clone()).unwrap();
        assert_eq!(ids(&hits), ["en"]);
        let hits = search("INV-2026", SearchMode::Regex, rows.clone()).unwrap();
        assert_eq!(ids(&hits), ["cn"]);
        let hits = search("Invoice Number 42", SearchMode::Exact, rows.clone()).unwrap();
        assert_eq!(ids(&hits), ["en"]);
        assert!(search("nothing-matches", SearchMode::Mixed, rows.clone())
            .unwrap()
            .is_empty());
        assert_eq!(search(" ", SearchMode::Mixed, rows).unwrap().len(), 4);
    }

    #[test]
    fn mode_parse_and_cycle_are_stable() {
        assert_eq!(SearchMode::parse(None), SearchMode::Mixed);
        assert_eq!(SearchMode::parse(Some("EXACT")), SearchMode::Exact);
        assert_eq!(SearchMode::parse(Some(" fuzzy ")), SearchMode::Fuzzy);
        assert_eq!(SearchMode::parse(Some("regexp")), SearchMode::Regex);
        assert_eq!(SearchMode::parse(Some("nope")), SearchMode::Mixed);
        assert_eq!(SearchMode::default(), SearchMode::Mixed);
        // 循环一周回到原值
        assert_eq!(
            SearchMode::Mixed.next().next().next().next(),
            SearchMode::Mixed
        );
    }

    #[test]
    fn empty_query_returns_rows_for_every_mode() {
        for mode in [
            SearchMode::Mixed,
            SearchMode::Exact,
            SearchMode::Fuzzy,
            SearchMode::Regex,
        ] {
            let rows = search("   ", mode, sample()).expect("空查询不报错");
            assert_eq!(rows.len(), 4, "mode={}", mode.as_str());
        }
    }

    #[test]
    fn exact_mode_matches_whole_target_only() {
        let hits = search("hello world", SearchMode::Exact, sample()).unwrap();
        assert_eq!(ids(&hits), ["hello"]);
        // 大小写不敏感
        let hits = search("hello", SearchMode::Exact, sample()).unwrap();
        assert_eq!(ids(&hits), ["upper"]);
        // 前缀不算全等
        assert!(search("hello wor", SearchMode::Exact, sample())
            .unwrap()
            .is_empty());
        // 命中来源 App 名
        let hits = search("safari", SearchMode::Exact, sample()).unwrap();
        assert_eq!(ids(&hits), ["link"]);
    }

    #[test]
    fn fuzzy_mode_matches_subsequence_and_prefix() {
        // 顺序子序列：声明命中 HELLO 与 hello world；全等/前缀档排在前
        let hits = search("hlo", SearchMode::Fuzzy, sample()).unwrap();
        assert_eq!(hits[0].id, "upper");
        assert!(hits.iter().any(|row| row.id == "hello"));
        // 前缀命中，且摘要更短的排前面
        let hits = search("hel", SearchMode::Fuzzy, sample()).unwrap();
        assert!(hits.iter().any(|row| row.id == "hello"));
        assert!(hits.iter().any(|row| row.id == "upper"));
        // 纯字面量 `^` 在模糊模式里不命中任何条目
        assert!(search("^https", SearchMode::Fuzzy, sample())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn regex_mode_anchors_to_full_text() {
        let hits = search("^https?://", SearchMode::Regex, sample()).unwrap();
        assert_eq!(ids(&hits), ["link"], "只有以 http(s):// 开头的条目命中");
        // 大小写不敏感
        let hits = search("^HELLO", SearchMode::Regex, sample()).unwrap();
        assert_eq!(ids(&hits), ["hello", "upper"]);
        // 不命中
        assert!(search("^zzz", SearchMode::Regex, sample())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn mixed_mode_unions_fuzzy_and_regex() {
        // 正则命中链接；模糊对 `^https` 无命中 → 结果来自正则
        let hits = search("^https?://", SearchMode::Mixed, sample()).unwrap();
        assert_eq!(ids(&hits), ["link"]);
        // 模糊命中 hello，正则也无害
        let hits = search("hello", SearchMode::Mixed, sample()).unwrap();
        assert!(hits.iter().any(|row| row.id == "hello"));
        // 模糊命中 + 正则命中不重复：`github` 只出现一次
        let hits = search("github", SearchMode::Mixed, sample()).unwrap();
        assert_eq!(ids(&hits), ["link"]);
    }

    #[test]
    fn invalid_regex_errors_in_regex_mode_but_not_in_mixed() {
        let err = search("(unclosed", SearchMode::Regex, sample()).unwrap_err();
        assert!(matches!(err, SearchError::InvalidRegex(_)));
        assert!(err.message().contains("正则表达式无效"));
        // 混合模式默认可用：非法正则退化为纯模糊，不报错、不 panic
        let hits = search("(unclosed", SearchMode::Mixed, sample()).expect("混合模式不报错");
        assert!(hits.is_empty());
        // 普通字符在混合模式仍能模糊命中
        let hits = search("(see", SearchMode::Mixed, sample()).expect("混合模式不报错");
        assert!(hits.is_empty());
    }

    #[test]
    fn highlight_ranges_use_unicode_scalar_indices() {
        // ASCII：find_iter 全部命中，大小写不敏感。
        assert_eq!(
            highlight_ranges("foo", SearchMode::Regex, "foo bar Foo"),
            vec![[0, 3], [8, 11]]
        );
        // 中文：每个汉字一个标量。
        assert_eq!(
            highlight_ranges("剪贴板", SearchMode::Regex, "好用剪贴板工具"),
            vec![[2, 5]]
        );
        // emoji（4 字节 / 2 个 UTF-16 单元）= 1 个 Unicode 标量，后续下标不按 UTF-16 错位。
        assert_eq!(
            highlight_ranges("board", SearchMode::Regex, "😀剪贴board"),
            vec![[3, 8]]
        );
        // exact：整串全等；子串不算 exact 命中。
        assert_eq!(
            highlight_ranges("board", SearchMode::Exact, "board"),
            vec![[0, 5]]
        );
        assert!(highlight_ranges("boar", SearchMode::Exact, "board").is_empty());
        // fuzzy 留空（不伪造位置）。
        assert!(highlight_ranges("bd", SearchMode::Fuzzy, "board").is_empty());
        // mixed：正则命中带范围；非法正则 / 空 query 为空且不 panic。
        assert_eq!(
            highlight_ranges("b.r", SearchMode::Mixed, "😀bar"),
            vec![[1, 4]]
        );
        assert!(highlight_ranges("(", SearchMode::Mixed, "foo").is_empty());
        assert!(highlight_ranges("  ", SearchMode::Regex, "foo").is_empty());
    }
}
