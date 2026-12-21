//! 通知音效库的纯逻辑：条目形状、文件名清洗、冲突命名与库内成员校验。
//!
//! 真实文件读写（复制 / 删除 / 试听）在桌面端命令层；这里只放可单测断言的口径。

use std::path::Path;

use serde::Serialize;

pub const BUILTIN_ID: &str = "builtin";
pub const BUILTIN_TITLE: &str = "内建（咔哒）";
/// macOS 系统音清单（id, 显示名）；显示名即 `/System/Library/Sounds/<Title>.aiff` 的文件名。
pub const SYSTEM_SOUNDS: [(&str, &str); 14] = [
    ("tink", "Tink"),
    ("pop", "Pop"),
    ("glass", "Glass"),
    ("ping", "Ping"),
    ("morse", "Morse"),
    ("hero", "Hero"),
    ("submarine", "Submarine"),
    ("blow", "Blow"),
    ("bottle", "Bottle"),
    ("frog", "Frog"),
    ("funk", "Funk"),
    ("purr", "Purr"),
    ("basso", "Basso"),
    ("sosumi", "Sosumi"),
];
/// 系统音 id 白名单（与 `SYSTEM_SOUNDS` 同序）；`notify.builtinSound` 键表引用它。
pub const SYSTEM_SOUND_IDS: [&str; 14] = [
    "tink",
    "pop",
    "glass",
    "ping",
    "morse",
    "hero",
    "submarine",
    "blow",
    "bottle",
    "frog",
    "funk",
    "purr",
    "basso",
    "sosumi",
];
/// 音效库接受的扩展名（小写，不带点）；与界面 accept 列表同一口径。
pub const AUDIO_EXTENSIONS: [&str; 6] = ["wav", "aiff", "aif", "mp3", "m4a", "caf"];
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_STEM_CHARS: usize = 64;

/// 音效条目（契约 `SoundEntry`）：id 是库内单层文件名，内建条目 id = `builtin`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundEntry {
    pub id: String,
    pub title: String,
    pub builtin: bool,
}

pub fn builtin_entry() -> SoundEntry {
    SoundEntry {
        id: BUILTIN_ID.to_string(),
        title: BUILTIN_TITLE.to_string(),
        builtin: true,
    }
}

/// 系统音 id → 显示名（aiff 文件名去掉扩展名）；未知 id 返回 None。
pub fn system_sound_title(id: &str) -> Option<&'static str> {
    SYSTEM_SOUNDS
        .iter()
        .find(|(sound_id, _)| *sound_id == id)
        .map(|(_, title)| *title)
}

/// 文件名的扩展名（小写）；不在白名单内返回 None。
pub fn audio_extension(name: &str) -> Option<&'static str> {
    let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    AUDIO_EXTENSIONS
        .iter()
        .copied()
        .find(|allowed| *allowed == ext)
}

/// 清洗上传文件名：只取单层文件名，扩展名必须在白名单内，文件名只留字母数字 / 中文 / `-_ `。
/// 非法返回中文错误（由命令层原样回给界面）。
pub fn sanitize_upload_name(original: &str) -> Result<String, String> {
    let base = original.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if base.is_empty() {
        return Err("音效文件名不能为空".to_string());
    }
    let ext = audio_extension(base)
        .ok_or_else(|| "不支持的音效格式：支持 wav / aiff / aif / mp3 / m4a / caf".to_string())?;
    let stem = Path::new(base)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    let mut cleaned = String::new();
    for ch in stem.chars() {
        if cleaned.chars().count() >= MAX_STEM_CHARS {
            break;
        }
        if ch.is_alphanumeric() || matches!(ch, '-' | '_' | ' ') {
            cleaned.push(ch);
        } else {
            cleaned.push('_');
        }
    }
    let cleaned = cleaned
        .trim_matches(|ch: char| ch.is_whitespace() || ch == '.' || ch == '_')
        .to_string();
    if cleaned.is_empty() {
        return Err("音效文件名无效：清洗后为空".to_string());
    }
    Ok(format!("{cleaned}.{ext}"))
}

/// 同名冲突时追加 `-2`、`-3`…（`click.wav` → `click-2.wav`），绝不覆盖已有文件。
pub fn unique_file_name(desired: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(desired) {
        return desired.to_string();
    }
    let path = Path::new(desired);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(desired);
    let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    let mut index: u32 = 2;
    loop {
        let candidate = if ext.is_empty() {
            format!("{stem}-{index}")
        } else {
            format!("{stem}-{index}.{ext}")
        };
        if !exists(&candidate) {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

/// 校验自定义音效 id：必须是单层音频文件名，拒绝内建 id / 路径分隔 / `..` / 隐藏文件。
pub fn validate_sound_id(id: &str) -> Result<(), String> {
    if id == BUILTIN_ID {
        return Err("内建音效不可删除或试听".to_string());
    }
    if id.is_empty()
        || id.starts_with('.')
        || id.contains('/')
        || id.contains('\\')
        || id.contains('\0')
        || id.contains("..")
    {
        return Err("非法的音效标识".to_string());
    }
    if audio_extension(id).is_none() {
        return Err("非法的音效标识：不是支持的音频文件".to_string());
    }
    let path = Path::new(id);
    let mut components = path.components();
    let single = matches!(components.next(), Some(std::path::Component::Normal(_)))
        && components.next().is_none();
    if !single {
        return Err("非法的音效标识".to_string());
    }
    Ok(())
}

/// 目录里的文件名 → 条目：内建永远在首位，自定义只留白名单音频并按标题（不区分大小写）排序。
pub fn entries_from_files<I: IntoIterator<Item = String>>(names: I) -> Vec<SoundEntry> {
    let mut entries: Vec<SoundEntry> = names
        .into_iter()
        .filter(|name| validate_sound_id(name).is_ok())
        .filter_map(|name| {
            let title = Path::new(&name).file_stem()?.to_str()?.to_string();
            if title.is_empty() {
                return None;
            }
            Some(SoundEntry {
                id: name,
                title,
                builtin: false,
            })
        })
        .collect();
    entries.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut all = vec![builtin_entry()];
    all.extend(entries);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_entry_serializes_camel_case_shape() {
        let value = serde_json::to_value(builtin_entry()).unwrap();
        assert_eq!(value["id"], "builtin");
        assert_eq!(value["title"], "内建（咔哒）");
        assert_eq!(value["builtin"], true);
        assert!(value.get("builtin_id").is_none());
    }

    #[test]
    fn system_sound_list_has_fourteen_stable_ids_and_titles() {
        assert_eq!(SYSTEM_SOUNDS.len(), 14);
        assert_eq!(SYSTEM_SOUND_IDS.len(), 14);
        assert_eq!(
            SYSTEM_SOUND_IDS,
            [
                "tink",
                "pop",
                "glass",
                "ping",
                "morse",
                "hero",
                "submarine",
                "blow",
                "bottle",
                "frog",
                "funk",
                "purr",
                "basso",
                "sosumi",
            ]
        );
        for (index, (id, title)) in SYSTEM_SOUNDS.iter().enumerate() {
            assert_eq!(SYSTEM_SOUND_IDS[index], *id);
            assert!(!title.is_empty(), "{id} 缺少显示名");
            assert_eq!(system_sound_title(id), Some(*title));
        }
        assert_eq!(SYSTEM_SOUNDS[0], ("tink", "Tink"));
        assert_eq!(system_sound_title("Pop"), None);
        assert_eq!(system_sound_title("unknown"), None);
        let mut ids: Vec<&str> = SYSTEM_SOUND_IDS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 14, "系统音 id 不能重复");
    }

    #[test]
    fn sanitize_keeps_single_name_and_whitelists_extension() {
        assert_eq!(
            sanitize_upload_name("My Click!.WAV").unwrap(),
            "My Click.wav"
        );
        assert_eq!(
            sanitize_upload_name("/tmp/a/b/ding.mp3").unwrap(),
            "ding.mp3"
        );
        assert!(sanitize_upload_name("note.txt")
            .unwrap_err()
            .contains("不支持的音效格式"));
        assert!(sanitize_upload_name("   ").is_err());
        assert!(sanitize_upload_name("___.wav").is_err());
    }

    #[test]
    fn unique_name_appends_suffix_on_conflict() {
        let existing = ["click.wav", "click-2.wav"];
        let next = unique_file_name("click.wav", |name| existing.contains(&name));
        assert_eq!(next, "click-3.wav");
        assert_eq!(
            unique_file_name("fresh.aiff", |name| existing.contains(&name)),
            "fresh.aiff"
        );
    }

    #[test]
    fn validate_rejects_traversal_builtin_and_non_audio() {
        for bad in [
            "",
            "builtin",
            "../outside.wav",
            "sub/click.wav",
            "sub\\click.wav",
            ".hidden.wav",
            "note.txt",
            "click.wav/..",
        ] {
            assert!(validate_sound_id(bad).is_err(), "{bad} 应被拒绝");
        }
        assert!(validate_sound_id("click.wav").is_ok());
        assert!(validate_sound_id("ding-2.MP3").is_ok());
        assert!(validate_sound_id("builtin").unwrap_err().contains("内建"));
    }

    #[test]
    fn entries_filter_sort_and_keep_builtin_first() {
        let entries = entries_from_files([
            "ding.mp3".to_string(),
            "note.txt".to_string(),
            "Alpha.wav".to_string(),
            "click.wav".to_string(),
            "sub".to_string(),
        ]);
        let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["builtin", "Alpha.wav", "click.wav", "ding.mp3"]);
        assert!(entries[0].builtin);
        assert_eq!(entries[0].title, BUILTIN_TITLE);
        assert!(entries[1..].iter().all(|entry| !entry.builtin));
        assert_eq!(entries[2].title, "click");
    }
}
