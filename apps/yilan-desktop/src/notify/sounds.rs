//! 自定义通知音效库（契约 §2 第 60–63 行 / §7）：`<config_dir>/yilan/sounds`。
//!
//! 列出 / 上传（从系统对话框选中的路径复制进库）/ 删除 / 试听。
//! 文件名清洗、冲突命名、成员校验在 `yilan_core::sound`（纯函数 + 单测）；
//! 这里负责真实文件读写，失败一律返回中文错误，不静默成功。

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::State;
use yilan_core::settings2::notify::SoundKind;
use yilan_core::sound::{
    entries_from_files, sanitize_upload_name, unique_file_name, validate_sound_id, SoundEntry,
    MAX_FILE_BYTES,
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

/// 试听：只允许自定义音效库内文件；按 `notify.inAppVolume` 播放。
pub fn preview_in(id: &str, dir: &Path, volume: f64) -> Result<(), String> {
    validate_sound_id(id)?;
    let target = dir.join(id);
    if !target.is_file() {
        return Err("音效不存在或已删除".to_string());
    }
    play_file(&target, volume.clamp(0.0, 1.0))
}

/// 内建音：macOS 自带系统音（不随应用打包资源）。
#[cfg(target_os = "macos")]
const BUILTIN_SOUND_PATH: &str = "/System/Library/Sounds/Tink.aiff";

/// 仅播放内建音；文件缺失时返回错误（调用方只记日志）。
pub(crate) fn play_builtin(volume: f64) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let path = Path::new(BUILTIN_SOUND_PATH);
        if !path.is_file() {
            return Err(format!("内建音效文件不存在：{BUILTIN_SOUND_PATH}"));
        }
        play_file(path, volume.clamp(0.0, 1.0))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = volume;
        Err("当前平台暂不支持内建音效".to_string())
    }
}

/// 音效库中第一个自定义音频（库不存在 / 为空 / 读失败 → None）。
fn first_custom_file(dir: &Path) -> Option<PathBuf> {
    let entries = list_in(dir).ok()?;
    entries
        .into_iter()
        .find(|entry| !entry.builtin)
        .map(|entry| dir.join(entry.id))
}

/// 按事件偏好的 `sound` 播放投递音效：内建 → 系统内建音；自定义 → 库内第一个自定义文件，
/// 库为空 / 读失败时回落内建并记日志。`volume` 为 `notify.inAppVolume`。
pub(crate) fn play_event_sound(kind: SoundKind, volume: f64) -> Result<(), String> {
    let volume = volume.clamp(0.0, 1.0);
    match kind {
        SoundKind::Builtin => play_builtin(volume),
        SoundKind::Custom => {
            let Some(dir) = paths::sounds_dir() else {
                eprintln!("yilan: 拿不到音效库目录，回落内建音");
                return play_builtin(volume);
            };
            match first_custom_file(&dir) {
                Some(path) => play_file(&path, volume),
                None => {
                    eprintln!("yilan: 音效库为空或不可读，回落内建音");
                    play_builtin(volume)
                }
            }
        }
    }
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
pub fn notify_sound_preview(
    id: String,
    store: State<'_, Arc<SettingsStore>>,
) -> Result<(), String> {
    let volume = store.current().notify.in_app_volume;
    preview_in(&id, &library_dir()?, volume)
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

    #[test]
    fn first_custom_file_picks_sorted_first_or_none_when_empty() {
        let root = TempDir::new("first");
        let library = root.0.join("sounds");
        assert_eq!(
            first_custom_file(&library),
            None,
            "目录不存在 → 无自定义文件"
        );
        fs::create_dir_all(&library).unwrap();
        assert_eq!(first_custom_file(&library), None, "空库 → 无自定义文件");
        write_file(&library.join("b.wav"), b"b");
        write_file(&library.join("a.mp3"), b"a");
        write_file(&library.join("note.txt"), b"ignored");
        assert_eq!(
            first_custom_file(&library),
            Some(library.join("a.mp3")),
            "custom 取库内排序后的第一个音频文件"
        );
    }
}
