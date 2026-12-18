//! 贴图窗持久化（桌面层）：`<config_dir>/yilan/pins.json` + `pins/pin-<id>.png`。
//!
//! 纯模型 / 校验在 `yilan_core::snip::pin_store`；这里只做文件读写、原子替换、
//! 缺失图片清理与「重启可恢复记录」筛选（可单测，不依赖 NSApplication）。

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use yilan_core::snip::pin_image::RgbaBuffer;
use yilan_core::snip::pin_store::{
    PinManifest, PinRecord, PIN_IMAGE_DIR, PIN_MANIFEST_FILE, PIN_MANIFEST_VERSION,
};

static STORE: OnceLock<Option<PinStore>> = OnceLock::new();

/// 配置目录下的贴图存储：根 = `<config_dir>/yilan`。
#[derive(Clone, Debug)]
pub struct PinStore {
    root: PathBuf,
}

impl PinStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(PIN_MANIFEST_FILE)
    }

    /// 相对图片路径 → 绝对路径；只接受普通相对段（拒绝绝对路径 / `..`）。
    pub fn image_path(&self, relative: &str) -> Option<PathBuf> {
        let path = Path::new(relative);
        if relative.trim().is_empty() || path.is_absolute() {
            return None;
        }
        let mut out = self.root.clone();
        for component in path.components() {
            match component {
                Component::Normal(part) => out.push(part),
                Component::CurDir => {}
                _ => return None,
            }
        }
        Some(out)
    }

    /// 读清单；文件不存在按空清单（首次使用），损坏 / 版本不符报错且不覆盖。
    pub fn load_manifest(&self) -> Result<PinManifest, String> {
        match fs::read_to_string(self.manifest_path()) {
            Ok(text) => PinManifest::parse_json(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PinManifest::new()),
            Err(error) => Err(format!("读取贴图清单失败：{error}")),
        }
    }

    pub fn save_manifest(&self, manifest: &PinManifest) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|error| format!("创建贴图配置目录失败：{error}"))?;
        let json = manifest.to_json_pretty()?;
        write_atomic(&self.manifest_path(), json.as_bytes())
    }

    /// RGBA 位图 → PNG 落盘；返回相对 yilan 配置目录的路径（写清单用）。
    pub fn write_image(&self, id: u64, buffer: &RgbaBuffer) -> Result<String, String> {
        let png = encode_png(buffer)?;
        let relative = format!("{PIN_IMAGE_DIR}/pin-{id}.png");
        let path = self
            .image_path(&relative)
            .ok_or_else(|| "贴图图片路径非法".to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("创建贴图图片目录失败：{error}"))?;
        }
        write_atomic(&path, &png)?;
        Ok(relative)
    }

    pub fn read_image(&self, relative: &str) -> Result<Vec<u8>, String> {
        let path = self
            .image_path(relative)
            .ok_or_else(|| format!("贴图图片路径非法：{relative}"))?;
        fs::read(&path).map_err(|error| format!("读取贴图图片失败（{relative}）：{error}"))
    }

    /// 删除单张贴图图片（关闭 / 销毁 / 清单剔除时调用；文件本就不存在不报错）。
    pub fn remove_image_file(&self, relative: &str) {
        let Some(path) = self.image_path(relative) else {
            return;
        };
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("yilan: 删除贴图图片失败（{}）：{error}", path.display()),
        }
    }

    /// 清理 `pins/` 下未被清单引用的孤儿 PNG。
    pub fn prune_orphans(&self, manifest: &PinManifest) {
        let directory = self.root.join(PIN_IMAGE_DIR);
        let Ok(entries) = fs::read_dir(&directory) else {
            return;
        };
        let referenced: Vec<PathBuf> = manifest
            .pins
            .iter()
            .filter_map(|record| self.image_path(&record.image))
            .collect();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
                continue;
            }
            if !referenced.iter().any(|kept| kept == &path) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    /// 启动恢复：筛掉坏记录 / 缺图记录并落盘，返回（清理后的清单，可恢复记录 + 图片字节）。
    pub fn load_restorable(&self) -> (PinManifest, Vec<(PinRecord, Vec<u8>)>) {
        let mut manifest = match self.load_manifest() {
            Ok(manifest) => manifest,
            Err(error) => {
                eprintln!("yilan: 贴图清单不可用：{error}");
                return (PinManifest::new(), Vec::new());
            }
        };
        let before = manifest.clone();
        let dropped =
            manifest.sanitize(|image| self.image_path(image).is_some_and(|path| path.is_file()));
        if !dropped.is_empty() {
            eprintln!(
                "yilan: 贴图清单剔除 {} 条无效 / 缺图记录：{dropped:?}",
                dropped.len()
            );
        }
        let mut restorable = Vec::with_capacity(manifest.pins.len());
        let mut kept = Vec::with_capacity(manifest.pins.len());
        for record in &manifest.pins {
            match self.read_image(&record.image) {
                Ok(bytes) => {
                    kept.push(record.clone());
                    restorable.push((record.clone(), bytes));
                }
                Err(error) => {
                    eprintln!("yilan: 贴图 {} 图片不可读，跳过恢复：{error}", record.image)
                }
            }
        }
        manifest.pins = kept;
        if manifest != before {
            if let Err(error) = self.save_manifest(&manifest) {
                eprintln!("yilan: 清理后的贴图清单落盘失败：{error}");
            }
        }
        self.prune_orphans(&manifest);
        (manifest, restorable)
    }
}

/// 进程内唯一存储；没有 config_dir 时返回 None（贴图照常工作，只是不持久化）。
pub fn install() -> Option<PinStore> {
    STORE
        .get_or_init(|| {
            dirs::config_dir().map(|directory| {
                let store = PinStore::new(directory.join("yilan"));
                eprintln!("yilan: 贴图持久化目录 {}", store.root().display());
                store
            })
        })
        .clone()
}

pub fn store() -> Option<PinStore> {
    STORE.get().cloned().flatten()
}

/// 相对图片路径约定（写清单与删图共用一处）。
pub fn image_relative(id: u64) -> String {
    format!("{PIN_IMAGE_DIR}/pin-{id}.png")
}

pub fn encode_png(buffer: &RgbaBuffer) -> Result<Vec<u8>, String> {
    let rgba = image::RgbaImage::from_raw(buffer.width, buffer.height, buffer.pixels.clone())
        .ok_or_else(|| "贴图位图尺寸不匹配".to_string())?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| format!("编码贴图失败：{error}"))?;
    Ok(png)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pins".to_string());
    let temporary = path.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    fs::write(&temporary, bytes).map_err(|error| format!("写贴图文件失败：{error}"))?;
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("落盘贴图文件失败：{error}")
    })
}

/// 测试 / 调试用：当前清单版本。
#[allow(dead_code)]
pub const MANIFEST_VERSION: u32 = PIN_MANIFEST_VERSION;

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::snip::pin_store::PinRecord;

    fn temp_store(tag: &str) -> PinStore {
        let root =
            std::env::temp_dir().join(format!("yilan-pin-store-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        PinStore::new(root)
    }

    fn buffer() -> RgbaBuffer {
        RgbaBuffer::new(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        )
    }

    fn record(id: u64, image: &str) -> PinRecord {
        PinRecord {
            id,
            image: image.to_string(),
            content: yilan_core::snip::pin_content::PinContent::Image,
            x: 10.0,
            y: 20.0,
            w: 120.0,
            h: 80.0,
            scale: 1.25,
            alpha: 0.7,
            rotated: 2,
            group: Some("g".to_string()),
            click_through: true,
            source_text: Some("ocr 结果".to_string()),
        }
    }

    #[test]
    fn writes_and_reads_manifest_and_image_round_trip() {
        let store = temp_store("roundtrip");
        let image = store.write_image(7, &buffer()).expect("写图片");
        assert_eq!(image, "pins/pin-7.png");
        let mut manifest = PinManifest::new();
        manifest.upsert(record(7, &image));
        manifest.set_group_hidden("g", true);
        store.save_manifest(&manifest).expect("写清单");
        let loaded = store.load_manifest().expect("读清单");
        assert_eq!(loaded, manifest);
        assert_eq!(
            store.read_image(&image).expect("读图片"),
            encode_png(&buffer()).unwrap()
        );
        let (restored, records) = store.load_restorable();
        assert_eq!(restored, manifest);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].0.id, 7);
        assert_eq!(records[0].0.alpha, 0.7);
        assert_eq!(records[0].0.rotated, 2);
        assert!(store.image_path("../escape.png").is_none());
        assert!(store.image_path("/abs.png").is_none());
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn restart_drops_missing_images_and_prunes_orphans() {
        let store = temp_store("missing");
        let image = store.write_image(1, &buffer()).expect("写图片");
        let mut manifest = PinManifest::new();
        manifest.upsert(record(1, &image));
        manifest.upsert(record(2, "pins/pin-2.png"));
        store.save_manifest(&manifest).expect("写清单");
        // 模拟另一张图已被用户删掉：重启后只恢复还存在的图，并回写清单。
        let (_, restorable) = store.load_restorable();
        assert_eq!(restorable.len(), 1);
        assert_eq!(restorable[0].0.id, 1);
        let cleaned = store.load_manifest().expect("读回清理后的清单");
        assert_eq!(cleaned.pins.len(), 1);
        assert_eq!(cleaned.pins[0].id, 1);
        // 孤儿 PNG 被清掉。
        let orphan = store.root().join("pins").join("pin-99.png");
        fs::write(&orphan, b"orphan").unwrap();
        store.prune_orphans(&cleaned);
        assert!(!orphan.exists());
        let _ = fs::remove_dir_all(store.root());
    }

    #[test]
    fn corrupt_manifest_is_not_overwritten() {
        let store = temp_store("corrupt");
        fs::create_dir_all(store.root()).unwrap();
        fs::write(store.manifest_path(), b"{ broken").unwrap();
        assert!(store.load_manifest().is_err());
        let (manifest, records) = store.load_restorable();
        assert!(manifest.pins.is_empty());
        assert!(records.is_empty());
        // 损坏文件原样保留，等待人工修复。
        assert_eq!(fs::read(store.manifest_path()).unwrap(), b"{ broken");
        let _ = fs::remove_dir_all(store.root());
    }
}
