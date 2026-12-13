//! 落盘文件名安全：basename 化、`..` → `_`、控制字符过滤、字节截断（保扩展名）、重名加序号。
//!
//! 契约 §3-3 冻结：取 basename、`..`→`_`、滤 U+0000-001F/U+007F、空→「未命名」；
//! 扫码名再截断到 200 字节（`scan::scan_name`）。`fileId` 只作字典键，不参与路径拼接。

/// 收件名上限（字节）：与扫码名一致，留出 ` (N)` 后缀余量。
pub const MAX_NAME_BYTES: usize = 200;
/// 空名/全非法时的兜底名。
pub const UNNAMED: &str = "未命名";

/// 安全落盘名：basename → `..`→`_` → 滤控制字符 → 截断 → 兜底。
pub fn sanitize(raw: &str) -> String {
    sanitize_with_limit(raw, MAX_NAME_BYTES)
}

/// 同 `sanitize`，但可指定字节上限（扫码页、测试用）。
pub fn sanitize_with_limit(raw: &str, limit: usize) -> String {
    let base = basename(raw);
    let stripped = collapse_dotdots(base);
    let filtered: String = stripped.chars().filter(|ch| !is_control(*ch)).collect();
    let trimmed = filtered
        .trim_start_matches(char::is_whitespace)
        .trim_end_matches(|ch: char| ch.is_whitespace() || ch == '.');
    let trimmed = if trimmed.is_empty() { UNNAMED } else { trimmed };
    truncate_name(trimmed, limit)
}

/// 取最后一段路径：`a/b\c.txt` → `c.txt`，`../../etc/passwd` → `passwd`。
pub fn basename(raw: &str) -> &str {
    raw.rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty())
        .unwrap_or("")
}

/// 连续两个点替换为下划线；单个点（隐藏文件、扩展名分隔）保留。
fn collapse_dotdots(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '.' && chars.peek() == Some(&'.') {
            out.push('_');
            chars.next();
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_control(ch: char) -> bool {
    matches!(ch, '\u{0}'..='\u{1f}' | '\u{7f}')
}

/// 字节截断但保留扩展名，且不切断 UTF-8 字符。
pub fn truncate_name(name: &str, limit: usize) -> String {
    if name.len() <= limit {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name);
    if let Some(extension) = extension {
        let suffix_len = extension.len() + 1;
        if suffix_len < limit {
            let budget = limit - suffix_len;
            let kept = take_bytes(stem, budget);
            return format!("{kept}.{extension}");
        }
    }
    take_bytes(name, limit)
}

/// 按字符边界取前 `budget` 字节（不切半个中文字）。
pub fn take_bytes(raw: &str, budget: usize) -> String {
    if raw.len() <= budget {
        return raw.to_string();
    }
    let mut end = budget;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    raw[..end].to_string()
}

/// 最后一个点之后的扩展名（不含点）；无扩展名、隐藏文件、点结尾都返回 `None`。
pub fn split_extension(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
            (stem, Some(extension))
        }
        _ => (name, None),
    }
}

/// 重名去重：`a.txt` 被占 → `a (1).txt`，再占 → `a (2).txt`（契约 §9-3）。
pub fn unique_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name);
    let mut index: u32 = 1;
    loop {
        let candidate = match extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        if !taken(&candidate) {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

#[cfg(test)]
#[path = "tests/naming.rs"]
mod tests;
