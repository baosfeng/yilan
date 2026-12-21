//! 自定义通知音效库（契约 §2 第 60–63 行 / §7）：`<config_dir>/yilan/sounds`。
//!
//! 列出 / 上传（从系统对话框选中的路径复制进库）/ 删除 / 试听。
//! 文件名清洗、冲突命名、成员校验在 `yilan_core::sound`（纯函数 + 单测）；
//! 这里负责真实文件读写，失败一律返回中文错误，不静默成功。

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::State;
use yilan_core::settings2::notify::{NotifySettings, SoundKind};
use yilan_core::sound::{
    entries_from_files, sanitize_upload_name, system_sound_title, unique_file_name,
    validate_sound_id, SoundEntry, MAX_FILE_BYTES, SYSTEM_SOUNDS,
};
use yilan_platform::paths;

use crate::settings::SettingsStore;

fn library_dir() -> Result<PathBuf, String> {
    paths::sounds_dir().ok_or_else(|| "拿不到配置目录，无法访问音效库".to_string())
}

/// 列出音效库：目录不存在时只有内建条目；读目录出错显式报错（不假装是空库）。
pub fn list_in(dir: &Path) -> Result<Vec<SoundEntry>, String> {
    let mut names = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|err| format!("读取音效目录失败：{err}"))?;
                let file_type = entry
                    .file_type()
                    .map_err(|err| format!("读取音效目录失败：{err}"))?;
                if !file_type.is_file() {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    names.push(name.to_string());
                }
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("读取音效目录失败：{err}")),
    }
    Ok(entries_from_files(names))
}

/// 上传：校验源文件 → 清洗文件名 → 冲突命名 → `create_new` 复制（绝不覆盖已有文件）。
pub fn upload_into(source: &Path, dir: &Path) -> Result<Vec<SoundEntry>, String> {
    let original = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "无法读取所选音效的文件名".to_string())?;
    let desired = sanitize_upload_name(original)?;
    let metadata = fs::metadata(source).map_err(|err| format!("无法读取所选音效文件：{err}"))?;
    if !metadata.is_file() {
        return Err("所选路径不是文件".to_string());
    }
    if metadata.len() == 0 {
        return Err("所选音效文件为空".to_string());
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(format!(
            "音效文件过大（上限 {} MB）",
            MAX_FILE_BYTES / 1024 / 1024
        ));
    }
    fs::create_dir_all(dir).map_err(|err| format!("无法创建音效目录：{err}"))?;
    let name = unique_file_name(&desired, |candidate| dir.join(candidate).exists());
    let target = dir.join(&name);
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|err| format!("无法写入音效文件：{err}"))?;
    let copied = (|| -> io::Result<u64> {
        let mut input = File::open(source)?;
        io::copy(&mut input, &mut output)
    })();
    if let Err(err) = copied {
        drop(output);
        let _ = fs::remove_file(&target);
        return Err(format!("复制音效失败：{err}"));
    }
    drop(output);
    list_in(dir)
}

/// 删除：只接受库内单层音频文件名；符号链接 / 目录 / 路径穿越都拒绝。
pub fn delete_in(id: &str, dir: &Path) -> Result<Vec<SoundEntry>, String> {
    validate_sound_id(id)?;
    let target = dir.join(id);
    let metadata = fs::symlink_metadata(&target).map_err(|_| "音效不存在或已删除".to_string())?;
    if !metadata.file_type().is_file() {
        return Err("音效不存在或不是文件".to_string());
    }
    fs::remove_file(&target).map_err(|err| format!("删除音效失败：{err}"))?;
    list_in(dir)
}

/// 音效库目录（契约 §1.3）：当前音色设置 + 系统音清单 + 自定义文件。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundCatalog {
    pub builtin_sound: String,
    pub custom_sound_id: String,
    pub system: Vec<SoundEntry>,
    pub custom: Vec<SoundEntry>,
}

/// 14 条系统音条目：id = `sys:<id>`，builtin=true 表示不可删除。
pub fn system_entries() -> Vec<SoundEntry> {
    SYSTEM_SOUNDS
        .iter()
        .map(|(id, title)| SoundEntry {
            id: format!("sys:{id}"),
            title: (*title).to_string(),
            builtin: true,
        })
        .collect()
}

/// 选中的播放文件（纯选择结果，便于单测）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SoundFile {
    Builtin(PathBuf),
    Custom(PathBuf),
}

const SYSTEM_SOUNDS_DIR: &str = "/System/Library/Sounds";

fn builtin_file_path(builtin: &str, exists: &dyn Fn(&Path) -> bool) -> Result<PathBuf, String> {
    let dir = Path::new(SYSTEM_SOUNDS_DIR);
    if let Some(title) = system_sound_title(builtin) {
        let candidate = dir.join(format!("{title}.aiff"));
        if exists(&candidate) {
            return Ok(candidate);
        }
    }
    let fallback = dir.join("Tink.aiff");
    if exists(&fallback) {
        Ok(fallback)
    } else {
        Err(format!("内建音效文件不存在：{}", fallback.display()))
    }
}

/// 指定系统音（`sys:<id>`）：未知 id 报错；文件缺失回落 Tink。
fn named_system_file(id: &str, exists: &dyn Fn(&Path) -> bool) -> Result<PathBuf, String> {
    let title = system_sound_title(id).ok_or_else(|| format!("未知的系统音效：{id}"))?;
    let candidate = Path::new(SYSTEM_SOUNDS_DIR).join(format!("{title}.aiff"));
    if exists(&candidate) {
        Ok(candidate)
    } else {
        builtin_file_path("tink", exists)
    }
}

fn custom_file_path(
    custom_dir: Option<&Path>,
    custom_files: &[String],
    custom_id: &str,
) -> Option<PathBuf> {
    let dir = custom_dir?;
    let selected = custom_files
        .iter()
        .find(|name| !custom_id.is_empty() && name.as_str() == custom_id)
        .or_else(|| custom_files.first())?;
    Some(dir.join(selected))
}

/// 选择事件音要播放的文件：内建按 `builtin` 选系统音（缺失回落 Tink）；
/// 自定义优先 `custom_id`（库内存在时），否则库内第一个，库空回落内建。
pub(crate) fn select_sound_file(
    kind: SoundKind,
    builtin: &str,
    custom_id: &str,
    custom_dir: Option<&Path>,
    custom_files: &[String],
    exists: &dyn Fn(&Path) -> bool,
) -> Result<SoundFile, String> {
    match kind {
        SoundKind::Builtin => builtin_file_path(builtin, exists).map(SoundFile::Builtin),
        SoundKind::Custom => match custom_file_path(custom_dir, custom_files, custom_id) {
            Some(path) => Ok(SoundFile::Custom(path)),
            None => builtin_file_path(builtin, exists).map(SoundFile::Builtin),
        },
    }
}

/// 解析试听目标："builtin" 播当前系统音；"custom" 播当前自定义音（空/无效回落第一个）；
/// "sys:<id>" 播指定系统音；其它按库内自定义文件名校验后播放。
pub(crate) fn select_preview_file(
    id: &str,
    builtin: &str,
    custom_id: &str,
    custom_dir: Option<&Path>,
    custom_files: &[String],
    exists: &dyn Fn(&Path) -> bool,
) -> Result<SoundFile, String> {
    match id {
        "builtin" => builtin_file_path(builtin, exists).map(SoundFile::Builtin),
        "custom" => select_sound_file(
            SoundKind::Custom,
            builtin,
            custom_id,
            custom_dir,
            custom_files,
            exists,
        ),
        other => match other.strip_prefix("sys:") {
            Some(system_id) => named_system_file(system_id, exists).map(SoundFile::Builtin),
            None => {
                validate_sound_id(other)?;
                let dir =
                    custom_dir.ok_or_else(|| "拿不到音效库目录，无法播放自定义音效".to_string())?;
                let path = dir.join(other);
                if exists(&path) {
                    Ok(SoundFile::Custom(path))
                } else {
                    Err("音效不存在或已删除".to_string())
                }
            }
        },
    }
}

/// 音效库中的自定义文件名（按标题排序；库不存在 / 空返回空列表）。
fn custom_files_in(dir: &Path) -> Result<Vec<String>, String> {
    Ok(list_in(dir)?
        .into_iter()
        .filter(|entry| !entry.builtin)
        .map(|entry| entry.id)
        .collect())
}

fn play_selection(selection: SoundFile, volume: f64) -> Result<(), String> {
    let path = match selection {
        SoundFile::Builtin(path) | SoundFile::Custom(path) => path,
    };
    play_file(&path, volume.clamp(0.0, 1.0))
}

/// 按事件偏好的 `sound` 播放投递音效：内建 → `builtin` 指定的系统音；自定义 → `custom_id`
/// 指定的库内文件，未指定 / 不存在时用库内第一个，库空 / 读失败回落内建并记日志。
pub(crate) fn play_event_sound(
    kind: SoundKind,
    builtin: &str,
    custom_id: &str,
    volume: f64,
) -> Result<(), String> {
    let volume = volume.clamp(0.0, 1.0);
    let dir = paths::sounds_dir();
    let custom_files = match (kind, dir.as_deref()) {
        (SoundKind::Custom, Some(dir)) => custom_files_in(dir).ok(),
        _ => None,
    };
    let exists = |path: &Path| path.is_file();
    let selection = select_sound_file(
        kind,
        builtin,
        custom_id,
        dir.as_deref(),
        custom_files.as_deref().unwrap_or(&[]),
        &exists,
    )?;
    if kind == SoundKind::Custom && matches!(selection, SoundFile::Builtin(_)) {
        eprintln!("yilan: 自定义音效不可用（库为空或未指定），回落内建音");
    }
    play_selection(selection, volume)
}

/// 试听：按当前设置与音效库解析目标后播放，音量取 `notify.inAppVolume`。
fn preview_sound(
    id: &str,
    notify: &NotifySettings,
    dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<(), String> {
    let needs_library = id == "custom" || (!id.starts_with("sys:") && id != "builtin");
    let custom_files = if needs_library {
        custom_files_in(dir).unwrap_or_default()
    } else {
        Vec::new()
    };
    let selection = select_preview_file(
        id,
        &notify.builtin_sound,
        &notify.custom_sound_id,
        Some(dir),
        &custom_files,
        exists,
    )?;
    play_selection(selection, notify.in_app_volume.clamp(0.0, 1.0))
}

#[cfg(target_os = "macos")]
pub(crate) fn play_file(path: &Path, volume: f64) -> Result<(), String> {
    let mut child = std::process::Command::new("/usr/bin/afplay")
        .arg("-v")
        .arg(format!("{volume:.2}"))
        .arg(path)
        .spawn()
        .map_err(|err| format!("无法播放音效：{err}"))?;
    // 不阻塞调用线程；后台回收子进程，避免僵尸进程堆积。
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn play_file(_path: &Path, _volume: f64) -> Result<(), String> {
    Err("当前平台暂不支持音效试听".to_string())
}

#[tauri::command]
pub fn notify_sound_list() -> Result<Vec<SoundEntry>, String> {
    list_in(&library_dir()?)
}

#[tauri::command]
pub fn notify_sound_upload(path: String) -> Result<Vec<SoundEntry>, String> {
    if path.trim().is_empty() {
        return Err("没有选择音效文件".to_string());
    }
    upload_into(Path::new(&path), &library_dir()?)
}

#[tauri::command]
pub fn notify_sound_delete(id: String) -> Result<Vec<SoundEntry>, String> {
    delete_in(&id, &library_dir()?)
}

#[tauri::command]
pub fn notify_sound_catalog(store: State<'_, Arc<SettingsStore>>) -> Result<SoundCatalog, String> {
    let settings = store.current();
    let entries = list_in(&library_dir()?)?;
    Ok(SoundCatalog {
        builtin_sound: settings.notify.builtin_sound,
        custom_sound_id: settings.notify.custom_sound_id,
        system: system_entries(),
        custom: entries.into_iter().filter(|entry| !entry.builtin).collect(),
    })
}

#[tauri::command]
pub fn notify_sound_preview(
    id: String,
    store: State<'_, Arc<SettingsStore>>,
) -> Result<(), String> {
    let settings = store.current();
    let exists = |path: &Path| path.is_file();
    preview_sound(&id, &settings.notify, &library_dir()?, &exists)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir()
                .join(format!("yilan-sound-{tag}-{}-{nonce}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn list_missing_dir_returns_only_builtin() {
        let root = TempDir::new("missing");
        let entries = list_in(&root.0.join("not-created")).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "builtin");
        assert!(entries[0].builtin);
    }

    #[test]
    fn upload_copies_sanitizes_conflicts_and_delete_removes_only_library_file() {
        let root = TempDir::new("upload");
        let source = root.0.join("incoming").join("My Click!.wav");
        let library = root.0.join("sounds");
        write_file(&source, b"RIFF-demo-audio");

        let first = upload_into(&source, &library).unwrap();
        assert_eq!(
            first
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["builtin", "My Click.wav"]
        );
        assert_eq!(first[1].title, "My Click");
        assert!(!first[1].builtin);
        assert!(source.is_file(), "上传是复制，源文件保留");

        let second = upload_into(&source, &library).unwrap();
        assert_eq!(second.len(), 3);
        assert!(library.join("My Click-2.wav").is_file());

        let after_delete = delete_in("My Click.wav", &library).unwrap();
        let ids: Vec<&str> = after_delete.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["builtin", "My Click-2.wav"]);
        assert!(source.is_file());
    }

    #[test]
    fn upload_rejects_missing_empty_and_non_audio_sources() {
        let root = TempDir::new("invalid");
        let library = root.0.join("sounds");
        let missing = root.0.join("nope.wav");
        assert!(upload_into(&missing, &library)
            .unwrap_err()
            .contains("无法读取所选音效文件"));

        let empty = root.0.join("empty.wav");
        write_file(&empty, b"");
        assert!(upload_into(&empty, &library).unwrap_err().contains("为空"));

        let note = root.0.join("note.txt");
        write_file(&note, b"hello");
        assert!(upload_into(&note, &library)
            .unwrap_err()
            .contains("不支持的音效格式"));

        let folder = root.0.join("folder.wav");
        fs::create_dir_all(&folder).unwrap();
        assert!(upload_into(&folder, &library)
            .unwrap_err()
            .contains("不是文件"));

        assert!(
            fs::read_dir(&library).is_err(),
            "校验失败不能创建库目录或落盘"
        );
    }

    #[test]
    fn delete_rejects_traversal_builtin_and_outside_files() {
        let root = TempDir::new("delete");
        let library = root.0.join("sounds");
        fs::create_dir_all(&library).unwrap();
        let outside = root.0.join("outside.wav");
        write_file(&outside, b"outside");

        for bad in ["../outside.wav", "sub/click.wav", "builtin", "note.txt"] {
            assert!(delete_in(bad, &library).is_err(), "{bad} 应被拒绝");
        }
        assert!(outside.is_file(), "库外文件不能被删");
        assert!(delete_in("missing.wav", &library)
            .unwrap_err()
            .contains("音效不存在"));
    }

    fn exists_in<'a>(paths: &'a [&'a str]) -> impl Fn(&Path) -> bool + 'a {
        move |path: &Path| paths.iter().any(|candidate| path == Path::new(candidate))
    }

    #[test]
    fn builtin_choice_uses_selected_sound_and_falls_back_to_tink() {
        let available = [
            "/System/Library/Sounds/Pop.aiff",
            "/System/Library/Sounds/Tink.aiff",
        ];
        let exists = exists_in(&available);
        assert_eq!(
            select_sound_file(SoundKind::Builtin, "pop", "", None, &[], &exists),
            Ok(SoundFile::Builtin(PathBuf::from(
                "/System/Library/Sounds/Pop.aiff"
            )))
        );
        for missing in ["sosumi", "airhorn", ""] {
            assert_eq!(
                select_sound_file(SoundKind::Builtin, missing, "", None, &[], &exists),
                Ok(SoundFile::Builtin(PathBuf::from(
                    "/System/Library/Sounds/Tink.aiff"
                ))),
                "{missing} 缺失或未知时回落 Tink"
            );
        }
        let never = |_: &Path| false;
        assert!(
            select_sound_file(SoundKind::Builtin, "pop", "", None, &[], &never).is_err(),
            "系统音全部缺失 → 报错（调用方只记日志）"
        );
    }

    #[test]
    fn custom_choice_prefers_selected_then_first_then_builtin() {
        let dir = Path::new("/library");
        let files = vec!["a.wav".to_string(), "b.wav".to_string()];
        let available = ["/System/Library/Sounds/Pop.aiff"];
        let exists = exists_in(&available);
        assert_eq!(
            select_sound_file(
                SoundKind::Custom,
                "pop",
                "b.wav",
                Some(dir),
                &files,
                &exists
            ),
            Ok(SoundFile::Custom(dir.join("b.wav")))
        );
        for custom_id in ["", "missing.wav"] {
            assert_eq!(
                select_sound_file(
                    SoundKind::Custom,
                    "pop",
                    custom_id,
                    Some(dir),
                    &files,
                    &exists
                ),
                Ok(SoundFile::Custom(dir.join("a.wav"))),
                "{custom_id:?} → 库内第一个"
            );
        }
        assert_eq!(
            select_sound_file(SoundKind::Custom, "pop", "b.wav", Some(dir), &[], &exists),
            Ok(SoundFile::Builtin(PathBuf::from(
                "/System/Library/Sounds/Pop.aiff"
            ))),
            "库空回落内建"
        );
        assert_eq!(
            select_sound_file(SoundKind::Custom, "pop", "b.wav", None, &files, &exists),
            Ok(SoundFile::Builtin(PathBuf::from(
                "/System/Library/Sounds/Pop.aiff"
            ))),
            "无音效库目录回落内建"
        );
        let never = |_: &Path| false;
        assert!(select_sound_file(SoundKind::Custom, "pop", "", None, &[], &never).is_err());
    }

    #[test]
    fn preview_accepts_builtin_custom_system_and_library_names() {
        let dir = Path::new("/library");
        let files = vec!["a.wav".to_string(), "b.wav".to_string()];
        let available = [
            "/System/Library/Sounds/Pop.aiff",
            "/System/Library/Sounds/Glass.aiff",
            "/System/Library/Sounds/Tink.aiff",
            "/library/b.wav",
        ];
        let exists = exists_in(&available);
        let pop = Ok(SoundFile::Builtin(PathBuf::from(
            "/System/Library/Sounds/Pop.aiff",
        )));
        let tink = Ok(SoundFile::Builtin(PathBuf::from(
            "/System/Library/Sounds/Tink.aiff",
        )));
        assert_eq!(
            select_preview_file("builtin", "pop", "b.wav", Some(dir), &files, &exists),
            pop
        );
        assert_eq!(
            select_preview_file("custom", "pop", "missing.wav", Some(dir), &files, &exists),
            Ok(SoundFile::Custom(dir.join("a.wav")))
        );
        assert_eq!(
            select_preview_file("sys:glass", "pop", "", Some(dir), &files, &exists),
            Ok(SoundFile::Builtin(PathBuf::from(
                "/System/Library/Sounds/Glass.aiff"
            )))
        );
        assert_eq!(
            select_preview_file("b.wav", "pop", "", Some(dir), &files, &exists),
            Ok(SoundFile::Custom(dir.join("b.wav")))
        );
        assert_eq!(
            select_preview_file("sys:sosumi", "pop", "", Some(dir), &files, &exists),
            tink,
            "指定系统音文件缺失回落 Tink"
        );
        for bad in [
            "sys:nope",
            "../a.wav",
            "missing.wav",
            "sub/b.wav",
            "note.txt",
        ] {
            assert!(
                select_preview_file(bad, "pop", "", Some(dir), &files, &exists).is_err(),
                "{bad} 应被拒绝"
            );
        }
    }

    #[test]
    fn catalog_lists_fourteen_builtin_system_sounds_and_camel_case_json() {
        let system = system_entries();
        assert_eq!(system.len(), 14);
        assert_eq!(system[0].id, "sys:tink");
        assert_eq!(system[0].title, "Tink");
        assert!(system.iter().all(|entry| entry.builtin));
        assert!(system.iter().all(|entry| entry.id.starts_with("sys:")));
        let catalog = SoundCatalog {
            builtin_sound: "pop".into(),
            custom_sound_id: "click.wav".into(),
            system,
            custom: vec![SoundEntry {
                id: "click.wav".into(),
                title: "click".into(),
                builtin: false,
            }],
        };
        let value = serde_json::to_value(&catalog).unwrap();
        assert_eq!(value["builtinSound"], "pop");
        assert_eq!(value["customSoundId"], "click.wav");
        assert_eq!(value["system"].as_array().unwrap().len(), 14);
        assert_eq!(value["system"][0]["id"], "sys:tink");
        assert_eq!(value["system"][0]["builtin"], true);
        assert_eq!(value["custom"][0]["id"], "click.wav");
        assert!(value.get("builtin_sound").is_none());
    }

    #[test]
    fn custom_files_in_keeps_only_sorted_library_audio() {
        let root = TempDir::new("custom-files");
        let library = root.0.join("sounds");
        assert!(custom_files_in(&library).unwrap().is_empty());
        write_file(&library.join("b.wav"), b"b");
        write_file(&library.join("a.mp3"), b"a");
        write_file(&library.join("note.txt"), b"ignored");
        assert_eq!(custom_files_in(&library).unwrap(), vec!["a.mp3", "b.wav"]);
    }
}
