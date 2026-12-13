//! 文件扩展名白名单分类、文件摘要与文本语义分类。
//!
//! 白名单显式列举（不写黑名单）；未知或混合类型统一归 other。

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::clipboard::limits;
use crate::clipboard::model::TextKind;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileCategory {
    Image,
    Video,
    Audio,
    Document,
    Code,
    Archive,
    Executable,
    Other,
}

impl FileCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "图片",
            Self::Video => "视频",
            Self::Audio => "音频",
            Self::Document => "文档",
            Self::Code => "代码",
            Self::Archive => "压缩包",
            Self::Executable => "可执行",
            Self::Other => "文件",
        }
    }
}

const IMAGE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "heic", "heif", "webp", "tiff", "tif", "bmp", "svg", "icns",
];
const VIDEO: &[&str] = &["mp4", "mov", "m4v", "avi", "mkv"];
const AUDIO: &[&str] = &["mp3", "wav", "aac", "flac", "m4a"];
const DOCUMENT: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "csv",
];
const CODE: &[&str] = &[
    "swift", "ts", "js", "rs", "py", "go", "java", "json", "yaml", "yml", "toml", "sh",
];
const ARCHIVE: &[&str] = &["zip", "7z", "rar", "tar", "gz"];
const EXECUTABLE: &[&str] = &["app", "pkg", "dmg", "exe", "msi"];

/// 扩展名（不带点、大小写不敏感）→ 分类。
pub fn classify_extension(extension: &str) -> FileCategory {
    let ext = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if IMAGE.contains(&ext.as_str()) {
        FileCategory::Image
    } else if VIDEO.contains(&ext.as_str()) {
        FileCategory::Video
    } else if AUDIO.contains(&ext.as_str()) {
        FileCategory::Audio
    } else if DOCUMENT.contains(&ext.as_str()) {
        FileCategory::Document
    } else if CODE.contains(&ext.as_str()) {
        FileCategory::Code
    } else if ARCHIVE.contains(&ext.as_str()) {
        FileCategory::Archive
    } else if EXECUTABLE.contains(&ext.as_str()) {
        FileCategory::Executable
    } else {
        FileCategory::Other
    }
}

/// 路径 → 分类；无扩展名归 other。
pub fn classify_path(path: &str) -> FileCategory {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(classify_extension)
        .unwrap_or(FileCategory::Other)
}

fn upper_extension(path: &str) -> Option<String> {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_uppercase())
}

/// 文件摘要：同扩展名给扩展名，同类给类别名，混合给「文件」。
pub fn summarize_files(paths: &[String], omitted: usize) -> String {
    let count = paths.len();
    if count == 0 {
        return "文件".to_string();
    }
    let extensions: Vec<Option<String>> = paths.iter().map(|path| upper_extension(path)).collect();
    let first = extensions.first().cloned().flatten();
    let same_ext = first.is_some() && extensions.iter().all(|ext| *ext == first);
    let categories: Vec<FileCategory> = paths.iter().map(|path| classify_path(path)).collect();
    let same_category = categories.windows(2).all(|pair| pair[0] == pair[1]);

    let label = if same_ext {
        first.unwrap_or_default()
    } else if same_category {
        categories[0].label().to_string()
    } else {
        FileCategory::Other.label().to_string()
    };
    let mut summary = format!("{count} 个文件 · {label}");
    if omitted > 0 {
        summary.push_str(&format!(" 等 {omitted} 个"));
    }
    summary
}

/// 路径列表截断到上限；返回 (保留, 被省略数量)。
pub fn truncate_paths(mut paths: Vec<String>, max: usize) -> (Vec<String>, usize) {
    if paths.len() <= max {
        return (paths, 0);
    }
    let omitted = paths.len() - max;
    paths.truncate(max);
    (paths, omitted)
}

/// 文本语义分类：URL / 邮箱 / 颜色 / JSON / 命令 / 普通文本。
pub fn text_kind(text: &str) -> TextKind {
    let value = text.trim();
    if value.is_empty() {
        return TextKind::Plain;
    }
    if value.starts_with("http://") || value.starts_with("https://") {
        return TextKind::Url;
    }
    if is_email(value) {
        return TextKind::Email;
    }
    if is_color(value) {
        return TextKind::Color;
    }
    if (value.starts_with('{') || value.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(value).is_ok()
    {
        return TextKind::Json;
    }
    if is_command(value) {
        return TextKind::Command;
    }
    TextKind::Plain
}

fn is_email(value: &str) -> bool {
    if value.contains(char::is_whitespace) || value.chars().filter(|ch| *ch == '@').count() != 1 {
        return false;
    }
    let Some((user, domain)) = value.split_once('@') else {
        return false;
    };
    !user.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

fn is_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|ch| ch.is_ascii_hexdigit())
}

fn is_command(value: &str) -> bool {
    if value.starts_with('$') {
        return true;
    }
    let first = value.split_whitespace().next().unwrap_or("");
    const COMMANDS: &[&str] = &[
        "sudo", "git", "cargo", "npm", "pnpm", "yarn", "brew", "cd", "ls", "rm", "cp", "mv",
        "docker", "kubectl", "ssh", "curl", "wget", "python", "python3", "node", "make",
    ];
    COMMANDS.contains(&first)
}

/// 平台层采集文件时共用的上限。
pub const FILE_PATH_LIMIT: usize = limits::MAX_FILE_PATHS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_whitelist_is_explicit() {
        assert_eq!(classify_extension("PNG"), FileCategory::Image);
        assert_eq!(classify_extension(".jpg"), FileCategory::Image);
        assert_eq!(classify_extension("mp4"), FileCategory::Video);
        assert_eq!(classify_extension("flac"), FileCategory::Audio);
        assert_eq!(classify_extension("xlsx"), FileCategory::Document);
        assert_eq!(classify_extension("ts"), FileCategory::Code);
        assert_eq!(classify_extension("7z"), FileCategory::Archive);
        assert_eq!(classify_extension("dmg"), FileCategory::Executable);
        assert_eq!(classify_extension("bin"), FileCategory::Other);
        assert_eq!(classify_extension(""), FileCategory::Other);
        assert_eq!(classify_path("/tmp/a.MOV"), FileCategory::Video);
        assert_eq!(classify_path("/tmp/noext"), FileCategory::Other);
    }

    #[test]
    fn file_summary_uses_extension_then_category_then_other() {
        let pngs = vec![
            "/a/x.png".to_string(),
            "/a/y.png".to_string(),
            "/a/z.png".to_string(),
        ];
        assert_eq!(summarize_files(&pngs, 0), "3 个文件 · PNG");
        let mixed_images = vec!["/a/x.png".to_string(), "/a/y.jpg".to_string()];
        assert_eq!(summarize_files(&mixed_images, 0), "2 个文件 · 图片");
        let mixed = vec!["/a/x.png".to_string(), "/a/y.mp4".to_string()];
        assert_eq!(summarize_files(&mixed, 0), "2 个文件 · 文件");
        assert_eq!(summarize_files(&pngs, 5), "3 个文件 · PNG 等 5 个");
        assert_eq!(summarize_files(&[], 0), "文件");
    }

    #[test]
    fn path_truncation_reports_omitted() {
        let paths: Vec<String> = (0..105).map(|index| format!("/tmp/{index}.png")).collect();
        let (kept, omitted) = truncate_paths(paths, limits::MAX_FILE_PATHS);
        assert_eq!(kept.len(), 100);
        assert_eq!(omitted, 5);
        let (kept, omitted) = truncate_paths(vec!["/tmp/a".to_string()], 100);
        assert_eq!(kept.len(), 1);
        assert_eq!(omitted, 0);
    }

    #[test]
    fn text_kinds_are_classified() {
        assert_eq!(text_kind("https://example.com"), TextKind::Url);
        assert_eq!(text_kind("a.b@example.com"), TextKind::Email);
        assert_eq!(text_kind("#1a2b3c"), TextKind::Color);
        assert_eq!(text_kind("{\"a\":1}"), TextKind::Json);
        assert_eq!(text_kind("git status"), TextKind::Command);
        assert_eq!(text_kind("$ ls"), TextKind::Command);
        assert_eq!(text_kind("普通文本"), TextKind::Plain);
        // 乱序内容不是 JSON，避免误判
        assert_eq!(text_kind("{oops"), TextKind::Plain);
    }
}
