//! 标签 / 集合 / 拖拽排序的纯逻辑（M12.5 / M12.7）。

use std::collections::HashSet;

/// 单条目最多标签数。
pub const MAX_TAGS_PER_ITEM: usize = 20;
/// 单个标签的最大字符数。
pub const TAG_MAX_CHARS: usize = 24;
/// 集合名最大字符数。
pub const COLLECTION_NAME_MAX_CHARS: usize = 40;

fn collapse_limited(raw: &str, max_chars: usize) -> String {
    let mut chars: Vec<char> = Vec::new();
    let mut pending_space = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !chars.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if chars.len() >= max_chars {
                break;
            }
            chars.push(' ');
            pending_space = false;
        }
        if chars.len() >= max_chars {
            break;
        }
        chars.push(ch);
    }
    chars.into_iter().collect()
}

/// 标签归一：去首尾空白、去前导 `#`、连续空白压成一个空格、最多 24 字符；空 → None。
pub fn normalize_tag(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let without_hash = trimmed.trim_start_matches('#').trim();
    let tag = collapse_limited(without_hash, TAG_MAX_CHARS);
    if tag.is_empty() {
        None
    } else {
        Some(tag)
    }
}

/// 归一 + 大小写不敏感去重（保留首次写法）+ 最多 20 个。
pub fn normalize_tags<'a>(input: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for raw in input {
        let Some(tag) = normalize_tag(raw) else {
            continue;
        };
        if !seen.insert(tag.to_lowercase()) {
            continue;
        }
        out.push(tag);
        if out.len() >= MAX_TAGS_PER_ITEM {
            break;
        }
    }
    out
}

/// 集合名归一：去首尾空白、压缩空白、最多 40 字符；空 → None。
pub fn normalize_collection_name(raw: &str) -> Option<String> {
    let name = collapse_limited(raw, COLLECTION_NAME_MAX_CHARS);
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// 拖拽移动：把 `from` 位置移到 `to`（均按 0 起下标）；越界原样返回。
pub fn move_id(ids: &[String], from: usize, to: usize) -> Vec<String> {
    let mut out = ids.to_vec();
    if from >= out.len() || out.is_empty() {
        return out;
    }
    let target = to.min(out.len() - 1);
    if from == target {
        return out;
    }
    let id = out.remove(from);
    out.insert(target, id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_trim_drop_hash_and_collapse_spaces() {
        assert_eq!(
            normalize_tag("  #工作  事项 ").as_deref(),
            Some("工作 事项")
        );
        assert_eq!(normalize_tag("###").as_deref(), None);
        assert_eq!(normalize_tag("   ").as_deref(), None);
        assert_eq!(normalize_tag("# rust").as_deref(), Some("rust"));
    }

    #[test]
    fn tags_are_case_insensitively_deduped_and_capped() {
        let tags = normalize_tags(["Rust", " rust ", "#RUST", "macos", "  ", "macos"]);
        assert_eq!(tags, ["Rust", "macos"]);
        let many: Vec<String> = (0..30).map(|i| format!("t{i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(normalize_tags(refs).len(), MAX_TAGS_PER_ITEM);
    }

    #[test]
    fn tag_and_collection_names_are_length_limited_by_chars() {
        let long = "一".repeat(60);
        assert_eq!(normalize_tag(&long).unwrap().chars().count(), TAG_MAX_CHARS);
        let long = format!("  团队  {}  ", "长".repeat(60));
        let name = normalize_collection_name(&long).unwrap();
        assert_eq!(name.chars().count(), COLLECTION_NAME_MAX_CHARS);
        assert!(normalize_collection_name("  ").is_none());
        assert_eq!(
            normalize_collection_name("  A   B ").as_deref(),
            Some("A B")
        );
    }

    #[test]
    fn move_id_moves_forward_backward_and_ignores_bad_indexes() {
        let ids: Vec<String> = ["a", "b", "c", "d"].iter().map(|v| v.to_string()).collect();
        assert_eq!(move_id(&ids, 0, 2), ["b", "c", "a", "d"]);
        assert_eq!(move_id(&ids, 3, 1), ["a", "d", "b", "c"]);
        assert_eq!(move_id(&ids, 2, 99), ["a", "b", "d", "c"]);
        assert_eq!(move_id(&ids, 1, 1), ids);
        assert_eq!(move_id(&ids, 9, 0), ids);
        assert!(move_id(&[], 0, 0).is_empty());
    }
}
