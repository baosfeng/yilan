//! 图片另存（M16.2 · G7）：把库里的原图复制到用户选定目录，不覆盖、不改原图。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use crate::clipboard::model::ClipKind;

/// 允许直接沿用的扩展名（小写）；不在白名单回落 png。
const EXTENSIONS: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif",
];

fn extension_of(source: &Path) -> String {
    source
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .filter(|ext| EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or_else(|| "png".to_string())
}

/// 把图片条目原图另存为 `<dir>/yilan-clip-<hash前8>.<ext>`；重名追加 `-2`、`-3` …
///
/// 失败返回可直接展示的中文错误；写入用 `create_new` 保证不覆盖已有文件。
pub fn save_image_copy(
    kind: ClipKind,
    source: Option<&Path>,
    dir: &Path,
    hash: &str,
) -> Result<String, String> {
    if kind != ClipKind::Image {
        return Err("仅图片条目可以另存".to_string());
    }
    let source = source.ok_or_else(|| "原图文件不存在".to_string())?;
    if !source.is_file() {
        return Err(format!("原图文件不存在：{}", source.display()));
    }
    if !dir.is_dir() {
        return Err(format!("目标目录不存在：{}", dir.display()));
    }
    let bytes = fs::read(source).map_err(|err| format!("读取原图失败：{err}"))?;
    let prefix: String = hash
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .take(8)
        .collect();
    let prefix = if prefix.is_empty() {
        "nohash".to_string()
    } else {
        prefix
    };
    let ext = extension_of(source);
    for attempt in 1..=9999u32 {
        let name = if attempt == 1 {
            format!("yilan-clip-{prefix}.{ext}")
        } else {
            format!("yilan-clip-{prefix}-{attempt}.{ext}")
        };
        let dest = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&dest) {
            Ok(mut file) => {
                if let Err(err) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
                    let _ = fs::remove_file(&dest);
                    return Err(format!("写入图片失败：{err}"));
                }
                return Ok(dest.to_string_lossy().into_owned());
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("无法写入目标目录：{err}")),
        }
    }
    Err("同名文件过多，请更换目录".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::hash::sha256_hex;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("yilan-clipux-{tag}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_copies_bytes_keeps_sha_and_never_overwrites() {
        let root = temp_dir("save");
        let source = root.join("original.png");
        let original = b"\x89PNG\r\n\x1a\noriginal-image-bytes";
        fs::write(&source, original).unwrap();
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        let hash = sha256_hex(original);
        let first = save_image_copy(ClipKind::Image, Some(&source), &out, &hash).unwrap();
        assert_eq!(
            first,
            out.join(format!("yilan-clip-{}.png", &hash[..8]))
                .to_string_lossy()
        );
        assert_eq!(sha256_hex(&fs::read(&first).unwrap()), hash);
        // 重名：追加 -2，不覆盖第一次的结果。
        let second = save_image_copy(ClipKind::Image, Some(&source), &out, &hash).unwrap();
        assert_eq!(
            second,
            out.join(format!("yilan-clip-{}-2.png", &hash[..8]))
                .to_string_lossy()
        );
        assert_eq!(sha256_hex(&fs::read(&second).unwrap()), hash);
        assert_eq!(sha256_hex(&fs::read(&first).unwrap()), hash);
        assert!(source.is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_rejects_non_image_and_missing_source() {
        let root = temp_dir("reject");
        let source = root.join("original.png");
        fs::write(&source, b"img").unwrap();
        let err =
            save_image_copy(ClipKind::Text, Some(&source), &root, "abcdef123456").unwrap_err();
        assert!(err.contains("仅图片"));
        let err = save_image_copy(
            ClipKind::Image,
            Some(&root.join("missing.png")),
            &root,
            "abcdef123456",
        )
        .unwrap_err();
        assert!(err.contains("不存在"));
        let _ = fs::remove_dir_all(&root);
    }
}
