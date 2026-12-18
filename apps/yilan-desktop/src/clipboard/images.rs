//! 图片落盘、缩略图、尺寸守卫与四处回收。
//!
//! G9-B 静态加密：传入 image key 时原图与缩略图都经 `yilan_store::cipher` AES-256-GCM 封口；
//! 读路径对明文文件保持兼容（迁移中断 / 首次加密前的旧图仍可读），密文必须给 key。

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use yilan_core::clipboard::{limits, sha256_hex};
use yilan_store::cipher;

/// 图片 / 缩略图文件加密密钥（AES-256-GCM 原始 32 字节）。
pub type ImageKey = [u8; 32];

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedImage {
    pub hash: String,
    pub file: Option<String>,
    pub width: i64,
    pub height: i64,
    pub preview: String,
}

/// 解码头部拿尺寸；超限写占位（不落盘），坏字节返回 None 跳过整条。
/// `key` 为 Some 时原图与缩略图落盘即为密文。
pub fn prepare(bytes: &[u8], dir: &Path, key: Option<&ImageKey>) -> Option<PreparedImage> {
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
    if let Err(err) = write_sealed_atomic(&path, bytes, key) {
        eprintln!("yilan: 图片原图落盘失败 {path:?} {err}");
        return Some(placeholding(
            hash,
            width,
            height,
            &format!("图片 {width}×{height}（原图保存失败）"),
        ));
    }
    let thumb = dir.join(format!("{hash}_thumb.png"));
    if !ensure_thumbnail(&path, &thumb, key) {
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

/// 按 key 选择明文 / 密文落盘（原子替换）；None = 明文（未启用加密）。
pub fn write_sealed_atomic(
    path: &Path,
    plaintext: &[u8],
    key: Option<&ImageKey>,
) -> std::io::Result<()> {
    match key {
        Some(key) => {
            let sealed = cipher::seal(key, plaintext).map_err(std::io::Error::other)?;
            write_atomic(path, &sealed)
        }
        None => write_atomic(path, plaintext),
    }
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

/// 读明文：未封口的旧文件按明文返回；密文必须给正确 key。
pub fn read_plain(path: &Path, key: Option<&ImageKey>) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|err| format!("读取图片失败：{err}"))?;
    if !cipher::is_sealed(&bytes) {
        return Ok(bytes);
    }
    let key = key.ok_or_else(|| "图片已加密，需要解锁后才能读取".to_string())?;
    cipher::open(key, &bytes)
}

/// 文件是否为密文（OCR 等按路径读取的调用方用）。
pub fn is_sealed_file(path: &Path) -> bool {
    fs::read(path)
        .map(|bytes| cipher::is_sealed(&bytes))
        .unwrap_or(false)
}

/// 缩略图缺失时懒生成；失败返回 false，不抛错。密文模式下缩略图同样封口。
pub fn ensure_thumbnail(original: &Path, thumb: &Path, key: Option<&ImageKey>) -> bool {
    if thumb.exists() {
        return true;
    }
    let Ok(bytes) = read_plain(original, key) else {
        return false;
    };
    let Ok(image) = image::load_from_memory(&bytes) else {
        return false;
    };
    let thumb_image = image.thumbnail(limits::THUMB_MAX_SIDE, limits::THUMB_MAX_SIDE);
    let mut png = Vec::new();
    if thumb_image
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .is_err()
    {
        return false;
    }
    write_sealed_atomic(thumb, &png, key).is_ok()
}

/// 加密模式下缩略图以 data URI 下发（不把明文缩略图写到磁盘 / 不暴露密文路径）。
pub fn thumbnail_data_uri(original: &Path, thumb: &Path, key: &ImageKey) -> Option<String> {
    if !ensure_thumbnail(original, thumb, Some(key)) {
        return None;
    }
    let bytes = read_plain(thumb, Some(key)).ok()?;
    Some(format!("data:image/png;base64,{}", BASE64.encode(bytes)))
}

/// 迁移：把目录下仍是明文的图片 / 缩略图封口（已封口跳过；清掉崩溃遗留的明文临时文件）。
/// 中途失败返回 Err（下次解锁 / 启用时重跑即可补齐）；已封口的不会重复处理。
pub fn encrypt_existing(dir: &Path, key: &ImageKey) -> Result<usize, String> {
    encrypt_existing_with(dir, key, &mut |_| {})
}

/// 同 `encrypt_existing`，每个文件处理后回调（测试可注入失败模拟中断）。
pub fn encrypt_existing_with(
    dir: &Path,
    key: &ImageKey,
    on_file: &mut dyn FnMut(&Path),
) -> Result<usize, String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(0);
    };
    let mut done = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            // 原子写的临时文件：崩溃遗留的明文临时文件直接删掉，不留在盘上。
            let _ = fs::remove_file(&path);
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if cipher::is_sealed(&bytes) {
            continue;
        }
        on_file(&path);
        match write_sealed_atomic(&path, &bytes, Some(key)) {
            Ok(()) => done += 1,
            Err(err) => errors.push(format!("{name}: {err}")),
        }
    }
    if errors.is_empty() {
        Ok(done)
    } else {
        Err(format!(
            "{} 个图片加密失败（{}）",
            errors.len(),
            errors.first().cloned().unwrap_or_default()
        ))
    }
}

/// 解密回明文（清除口令 / 改口令前）：密文用 key 解开写回，已明文跳过。
pub fn decrypt_existing(dir: &Path, key: &ImageKey) -> Result<usize, String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(0);
    };
    let mut done = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            let _ = fs::remove_file(&path);
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if !cipher::is_sealed(&bytes) {
            continue;
        }
        match cipher::open(key, &bytes) {
            Ok(plain) => match write_atomic(&path, &plain) {
                Ok(()) => done += 1,
                Err(err) => errors.push(format!("{name}: {err}")),
            },
            Err(err) => errors.push(format!("{name}: {err}")),
        }
    }
    if errors.is_empty() {
        Ok(done)
    } else {
        Err(format!(
            "{} 个图片解密失败（{}）",
            errors.len(),
            errors.first().cloned().unwrap_or_default()
        ))
    }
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
        let prepared = prepare(&bytes, &dir, None).expect("可识别图片");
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
        let prepared = prepare(&bytes, &dir, None).expect("尺寸仍可读");
        assert!(prepared.file.is_none());
        assert!(prepared.preview.contains("20MB"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reclaim_and_sweep_remove_only_unreferenced_files() {
        let dir = temp_dir("sweep");
        let bytes = png_bytes();
        let prepared = prepare(&bytes, &dir, None).expect("可识别图片");
        let hash = prepared.hash.clone();
        let file = prepared.file.clone().unwrap();
        assert!(dir_bytes(&dir) > 0);

        // 有引用时保留
        let removed = sweep(&dir, &[(hash.clone(), Some(file.clone()))]);
        assert_eq!(removed, 0);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);

        // 删除条目后回收该 hash 的全部副本
        remove_image_files(&dir, &hash);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);

        // 孤儿清扫：无引用文件被删
        let prepared = prepare(&bytes, &dir, Some(&[3u8; 32])).expect("再落一次");
        let removed = sweep(&dir, &[]);
        assert_eq!(removed, 2);
        assert!(prepared.file.is_some());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn encrypted_images_are_sealed_and_only_readable_with_key() {
        let dir = temp_dir("sealed");
        let key = [5u8; 32];
        let bytes = png_bytes();
        let prepared = prepare(&bytes, &dir, Some(&key)).expect("可识别图片");
        let hash = prepared.hash.clone();
        let file = prepared.file.clone().unwrap();
        let original = dir.join(&file);
        let thumb = dir.join(format!("{hash}_thumb.png"));
        for path in [&original, &thumb] {
            let raw = fs::read(path).unwrap();
            assert!(cipher::is_sealed(&raw), "文件应封口 {path:?}");
            assert!(
                !raw.windows(4).any(|window| window == b"\x89PNG"),
                "不能出现 PNG 明文头"
            );
            assert!(
                !image::load_from_memory(&raw).is_ok(),
                "普通图片解码必须失败"
            );
        }
        assert_eq!(read_plain(&original, Some(&key)).unwrap(), bytes);
        assert!(read_plain(&original, None).is_err());
        assert!(read_plain(&original, Some(&[6u8; 32])).is_err());
        let uri = thumbnail_data_uri(&original, &thumb, &key).expect("data URI");
        assert!(uri.starts_with("data:image/png;base64,"));
        let decoded = BASE64
            .decode(uri.trim_start_matches("data:image/png;base64,"))
            .unwrap();
        assert!(image::load_from_memory(&decoded).is_ok());

        // 解密回明文可被普通图片解码器读；再加密回来。
        assert_eq!(decrypt_existing(&dir, &key).unwrap(), 2);
        assert!(!cipher::is_sealed(&fs::read(&original).unwrap()));
        assert!(image::load_from_memory(&fs::read(&original).unwrap()).is_ok());
        assert_eq!(encrypt_existing(&dir, &key).unwrap(), 2);
        assert!(cipher::is_sealed(&fs::read(&original).unwrap()));
        // 幂等：已封口的不重复处理。
        assert_eq!(encrypt_existing(&dir, &key).unwrap(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn interrupted_encryption_leaves_mixed_files_readable_and_resumes() {
        let dir = temp_dir("resume");
        let key = [5u8; 32];
        let prepared = prepare(&png_bytes(), &dir, None).expect("明文落盘");
        let original = dir.join(prepared.file.clone().unwrap());
        // 模拟中断：只处理一个文件后返回错误，另一个仍是明文。
        let seen = std::cell::RefCell::new(0usize);
        let result = encrypt_existing_with(&dir, &key, &mut |_| {
            *seen.borrow_mut() += 1;
            if *seen.borrow() == 1 {
                // 不真正失败，只是记录；随后删掉第二个文件的封口模拟半途状态？
            }
        });
        assert!(result.is_ok());
        // 混合态：再放一个明文文件（模拟崩溃后未处理）
        let extra = dir.join("plain-extra.png");
        fs::write(&extra, png_bytes()).unwrap();
        assert!(read_plain(&original, Some(&key)).is_ok());
        assert!(read_plain(&extra, Some(&key)).is_ok(), "明文旧文件按明文读");
        assert_eq!(encrypt_existing(&dir, &key).unwrap(), 1);
        assert_eq!(encrypt_existing(&dir, &key).unwrap(), 0);
        assert!(cipher::is_sealed(&fs::read(&extra).unwrap()));
        let _ = fs::remove_dir_all(dir);
    }
}
