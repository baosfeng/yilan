//! 图片落盘、缩略图、尺寸守卫与四处回收。

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use yilan_core::clipboard::{limits, sha256_hex};

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedImage {
    pub hash: String,
    pub file: Option<String>,
    pub width: i64,
    pub height: i64,
    pub preview: String,
}

/// 解码头部拿尺寸；超限写占位（不落盘），坏字节返回 None 跳过整条。
pub fn prepare(bytes: &[u8], dir: &Path) -> Option<PreparedImage> {
    let format = image::guess_format(bytes).ok()?;
    let (width, height) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    let (width, height) = (i64::from(width), i64::from(height));
    let hash = sha256_hex(bytes);
    let pixels = u64::from(width.max(0) as u32) * u64::from(height.max(0) as u32);
    let max_side = width.max(height).max(0) as u64;

    if bytes.len() > limits::IMAGE_MAX_BYTES {
        return Some(placeholding(
            hash,
            width,
            height,
            &format!("图片 {width}×{height}（原图超过 20MB 上限，未保存）"),
        ));
    }
    if pixels > limits::IMAGE_MAX_PIXELS || max_side > u64::from(limits::IMAGE_MAX_SIDE) {
        return Some(placeholding(
            hash,
            width,
            height,
            &format!("图片 {width}×{height}（超过像素上限，未保存）"),
        ));
    }

    let extension = format.extensions_str().first().copied().unwrap_or("bin");
    let file = format!("{hash}.{extension}");
    let path = dir.join(&file);
    if let Err(err) = write_atomic(&path, bytes) {
        eprintln!("yilan: 图片原图落盘失败 {path:?} {err}");
        return Some(placeholding(
            hash,
            width,
            height,
            &format!("图片 {width}×{height}（原图保存失败）"),
        ));
    }
    let thumb = dir.join(format!("{hash}_thumb.png"));
    if !ensure_thumbnail(&path, &thumb) {
        eprintln!("yilan: 缩略图生成失败 {thumb:?}");
    }
    Some(PreparedImage {
        hash,
        file: Some(file),
        width,
        height,
        preview: format!("图片 {width}×{height}"),
    })
}

fn placeholding(hash: String, width: i64, height: i64, preview: &str) -> PreparedImage {
    PreparedImage {
        hash,
        file: None,
        width,
        height,
        preview: preview.to_string(),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = temp_path(path);
    fs::write(&temp, bytes)?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    path.with_file_name(format!(".{name}.{nanos}.tmp"))
}

/// 缩略图缺失时懒生成；失败返回 false，不抛错。
pub fn ensure_thumbnail(original: &Path, thumb: &Path) -> bool {
    if thumb.exists() {
        return true;
    }
    let Ok(bytes) = fs::read(original) else {
        return false;
    };
    let Ok(image) = image::load_from_memory(&bytes) else {
        return false;
    };
    let thumb_image = image.thumbnail(limits::THUMB_MAX_SIDE, limits::THUMB_MAX_SIDE);
    let temp = temp_path(thumb);
    if thumb_image
        .save_with_format(&temp, image::ImageFormat::Png)
        .is_err()
    {
        let _ = fs::remove_file(&temp);
        return false;
    }
    if fs::rename(&temp, thumb).is_err() {
        let _ = fs::remove_file(&temp);
        return false;
    }
    true
}

/// 删除同一哈希的所有副本（原图任意扩展名 + 缩略图）；失败只记日志。
pub fn remove_image_files(dir: &Path, hash: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(hash) {
            continue;
        }
        let rest = &name[hash.len()..];
        if !(rest.starts_with('.') || rest.starts_with('_')) {
            continue;
        }
        if let Err(err) = fs::remove_file(entry.path()) {
            eprintln!("yilan: 删除图片失败 {:?} {err}", entry.path());
        }
    }
}

/// 目录第一层文件字节合计；目录不存在按 0。
pub fn dir_bytes(dir: &Path) -> i64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len() as i64)
        .sum()
}

pub fn file_bytes(dir: &Path, file: &str) -> i64 {
    fs::metadata(dir.join(file))
        .map(|meta| meta.len() as i64)
        .unwrap_or(0)
}

/// 孤儿清扫：只删既不在 image_path、也不以存活 content_hash 开头的文件。
pub fn sweep(dir: &Path, references: &[(String, Option<String>)]) -> usize {
    if !dir.exists() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut hashes: Vec<&str> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    for (hash, image_path) in references {
        hashes.push(hash.as_str());
        if let Some(path) = image_path {
            names.push(path.as_str());
        }
    }
    let mut removed = 0;
    for entry in entries.flatten() {
        if !entry.path().is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let referenced = names.iter().any(|value| *value == name);
        let alive = hashes.iter().any(|hash| {
            if !name.starts_with(hash) {
                return false;
            }
            let rest = &name[hash.len()..];
            rest.starts_with('.') || rest.starts_with('_')
        });
        if referenced || alive {
            continue;
        }
        if fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-clip-images-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png_bytes() -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(8, 6, image::Rgba([200, 100, 50, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn prepare_writes_original_and_thumbnail() {
        let dir = temp_dir("prepare");
        let bytes = png_bytes();
        let prepared = prepare(&bytes, &dir).expect("可识别图片");
        assert_eq!(prepared.width, 8);
        assert_eq!(prepared.height, 6);
        assert_eq!(prepared.preview, "图片 8×6");
        let file = prepared.file.clone().expect("保存原图");
        assert!(file.ends_with(".png"));
        assert!(dir.join(&file).exists());
        assert!(dir.join(format!("{}_thumb.png", prepared.hash)).exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn oversized_bytes_become_placeholder_without_file() {
        let dir = temp_dir("oversize");
        let mut bytes = png_bytes();
        bytes.resize(limits::IMAGE_MAX_BYTES + 1, 0);
        let prepared = prepare(&bytes, &dir).expect("尺寸仍可读");
        assert!(prepared.file.is_none());
        assert!(prepared.preview.contains("20MB"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reclaim_and_sweep_remove_only_unreferenced_files() {
        let dir = temp_dir("sweep");
        let bytes = png_bytes();
        let prepared = prepare(&bytes, &dir).expect("可识别图片");
        let hash = prepared.hash.clone();
        let file = prepared.file.clone().unwrap();
        assert!(dir_bytes(&dir) > 0);

        // 有引用时保留
        let removed = sweep(&dir, &[(hash.clone(), Some(file.clone()))]);
        assert_eq!(removed, 0);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);

        // 删除条目后回收该哈希的全部副本
        remove_image_files(&dir, &hash);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);

        // 孤儿清扫：无引用文件被删
        let prepared = prepare(&bytes, &dir).expect("再落一次");
        let removed = sweep(&dir, &[]);
        assert_eq!(removed, 2);
        assert!(prepared.file.is_some());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }
}
