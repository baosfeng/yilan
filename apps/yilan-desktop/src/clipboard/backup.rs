//! 导入导出的文件编排（M12.1）：备份包目录、items.json、images/。
//!
//! 导出：`<parent>/yilan-clipboard-<yyyyMMdd-HHmmss>/`（items.json + images/），
//!       同名目录已存在追加 `-2`，绝不静默覆盖。
//! 导入：先解析并校验清单 → 备份现有库 → 拷图片 → 单事务合并；任一步失败都不落半批，
//!       并删掉本轮新拷进去的图片文件。

use std::fs;
use std::path::{Path, PathBuf};

use yilan_core::clipboard::export::{
    backup_name, bundle_name, unique_bundle_name, unique_by_hash, validate, ExportManifest,
    BUNDLE_PREFIX, IMAGES_DIR, MANIFEST_FILE,
};
use yilan_core::clipboard::{ClipExportResult, ClipImportPreview, ClipImportResult, ClipRow};
use yilan_store::Store;

use super::images;

/// 导出/导入的工作环境：命令层与单测共用，不依赖 AppHandle / 全局状态。
pub struct BackupEnv<'a> {
    pub store: &'a Store,
    pub images_dir: Option<&'a Path>,
    /// 数据库文件路径；导入前备份落在它的同目录。
    pub db_path: Option<&'a Path>,
    /// 加密态图片密钥（G9-B）：导出解成明文包 / 导入落密文；None = 明文态。
    pub image_key: Option<&'a [u8; 32]>,
}

/// 默认根目录：`~/Downloads/yilan-clipboard`（拿不到 Downloads 退到 home）。
pub fn default_root() -> Option<PathBuf> {
    let base = dirs::download_dir().or_else(dirs::home_dir)?;
    Some(base.join("yilan-clipboard"))
}

/// 导出整库到 `parent` 下的新包目录；默认跳过敏感条目，`include_secret=true` 才导出（M16.4 · G8）。
pub fn export(
    env: &BackupEnv<'_>,
    parent: &Path,
    now: f64,
    include_secret: bool,
) -> ClipExportResult {
    if let Err(err) = fs::create_dir_all(parent) {
        return ClipExportResult::failed(format!("无法创建导出目录 {}：{err}", parent.display()));
    }
    let base = bundle_name(now);
    let name = unique_bundle_name(&base, |candidate| parent.join(candidate).exists());
    let dir = parent.join(&name);
    let images_out = dir.join(IMAGES_DIR);

    let all_rows = match env.store.all_rows() {
        Ok(rows) => rows,
        Err(err) => return ClipExportResult::failed(format!("读取历史失败：{err}")),
    };
    let skipped_secret = if include_secret {
        0
    } else {
        all_rows.iter().filter(|row| row.is_secret).count() as i64
    };
    let rows: Vec<ClipRow> = if include_secret {
        all_rows
    } else {
        all_rows.into_iter().filter(|row| !row.is_secret).collect()
    };
    if let Err(err) = fs::create_dir_all(&images_out) {
        return ClipExportResult::failed(format!("无法创建图片目录：{err}"));
    }

    let manifest = ExportManifest::build(&rows, now);
    let mut images = 0i64;
    for row in &rows {
        let (Some(file), Some(source_dir)) = (row.image_file.as_deref(), env.images_dir) else {
            continue;
        };
        let from = source_dir.join(file);
        if !from.is_file() {
            // 原图已被外部删除：条目照导，图片文件缺席，导入时按元信息还原。
            continue;
        }
        // 导出包始终是明文（仅解锁态可导出）：加密图片先解密再写包。
        match images::read_plain(&from, env.image_key) {
            Ok(bytes) => {
                if fs::write(images_out.join(file), &bytes).is_ok() {
                    images += 1;
                }
            }
            Err(err) => eprintln!("yilan: 导出图片失败 {file}：{err}"),
        }
    }

    let json = match serde_json::to_string_pretty(&manifest) {
        Ok(json) => json,
        Err(err) => return ClipExportResult::failed(format!("清单序列化失败：{err}")),
    };
    if let Err(err) = fs::write(dir.join(MANIFEST_FILE), json) {
        return ClipExportResult::failed(format!("写入 items.json 失败：{err}"));
    }

    let items = rows.len() as i64;
    let message = if skipped_secret > 0 {
        format!("已导出 {items} 条（跳过敏感 {skipped_secret} 条，图片 {images} 张）")
    } else {
        format!("已导出 {items} 条（图片 {images} 张）")
    };
    ClipExportResult {
        ok: true,
        dir: dir.to_string_lossy().into_owned(),
        items,
        images,
        message,
    }
}

/// 导入预检：只读清单，给用户看「哪个包 / 多少条 / 多少图 / 备份会落在哪」。
pub fn preview(env: &BackupEnv<'_>, dir: Option<PathBuf>, now: f64) -> ClipImportPreview {
    let bundle = match resolve_bundle_dir(dir) {
        Ok(bundle) => bundle,
        Err(message) => return ClipImportPreview::failed(message),
    };
    let manifest = match read_manifest(&bundle) {
        Ok(manifest) => manifest,
        Err(message) => {
            return ClipImportPreview {
                dir: bundle.to_string_lossy().into_owned(),
                ..ClipImportPreview::failed(message)
            };
        }
    };
    let images_dir = bundle.join(IMAGES_DIR);
    let images = manifest
        .items
        .iter()
        .filter(|item| {
            item.image_file
                .as_deref()
                .map(|file| images_dir.join(file).is_file())
                .unwrap_or(false)
        })
        .count() as i64;
    let backup_path = env
        .db_path
        .map(|path| {
            planned_backup_path(path, now)
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_default();
    ClipImportPreview {
        ok: true,
        dir: bundle.to_string_lossy().into_owned(),
        items: manifest.items.len() as i64,
        images,
        backup_path,
        message: format!("将导入 {} 条（图片 {images} 张）", manifest.items.len()),
    }
}

/// 真正导入：备份 → 拷图 → 单事务合并；失败回滚并清理本轮新拷的图片。
pub fn import(env: &BackupEnv<'_>, dir: &Path, now: f64) -> ClipImportResult {
    let dir_text = dir.to_string_lossy().into_owned();
    let manifest = match read_manifest(dir) {
        Ok(manifest) => manifest,
        Err(message) => return ClipImportResult::failed(message, &dir_text, None),
    };

    let (items, _) = unique_by_hash(&manifest.items);
    let bundle_images = dir.join(IMAGES_DIR);

    // 1) 先备份现有库：备份失败就不导入（破坏性操作优先可恢复）。
    let Some(db_path) = env.db_path else {
        return ClipImportResult::failed("数据库路径不可用，已取消导入", &dir_text, None);
    };
    let backup = planned_backup_path(db_path, now);
    if let Err(err) = env.store.backup_to(&backup) {
        return ClipImportResult::failed(
            format!("备份现有库失败，已取消导入：{err}"),
            &dir_text,
            None,
        );
    }
    let backup_text = backup.to_string_lossy().into_owned();

    // 2) 图片先落盘（记录本轮新建的文件，失败时删掉）。
    let mut created: Vec<PathBuf> = Vec::new();
    let mut rows: Vec<ClipRow> = Vec::with_capacity(items.len());
    for item in &items {
        // id 为空交给 store 生成；非空且本地冲突时 store 也会换新 id。
        let mut row = item.to_row(item.id.clone());
        if let (Some(file), Some(target_dir)) = (item.image_file.as_deref(), env.images_dir) {
            let source = bundle_images.join(file);
            let target = target_dir.join(file);
            if source.is_file() {
                if !target.exists() && fs::create_dir_all(target_dir).is_ok() {
                    // 包内是明文；目标在加密态时直接落密文。
                    match fs::read(&source).and_then(|bytes| {
                        images::write_sealed_atomic(&target, &bytes, env.image_key)
                    }) {
                        Ok(()) => created.push(target.clone()),
                        Err(err) => {
                            eprintln!("yilan: 导入图片落盘失败 {}：{err}", target.display())
                        }
                    }
                }
                // 缩略图不随包走：导入时就地补，列表卡片能立刻预览，不用等详情区懒生成。
                if target.exists() {
                    let thumb = target_dir.join(format!("{}_thumb.png", item.content_hash));
                    images::ensure_thumbnail(&target, &thumb, env.image_key);
                }
            } else {
                // 包内缺图：只还原元信息，不假装图片还在。
                row.image_file = None;
            }
        }
        rows.push(row);
    }

    // 3) 单事务合并；失败整批回滚 + 删掉本轮新拷图片。
    match env.store.import_rows(&rows) {
        Ok(stats) => {
            let images = created.len() as i64;
            ClipImportResult {
                ok: true,
                dir: dir_text,
                imported: stats.imported,
                skipped: stats.skipped,
                images,
                backup_path: Some(backup_text.clone()),
                message: format!(
                    "已导入 {} 条（跳过 {} 条重复，图片 {images} 张）· 备份：{backup_text}",
                    stats.imported, stats.skipped
                ),
            }
        }
        Err(err) => {
            for path in &created {
                let _ = fs::remove_file(path);
            }
            ClipImportResult::failed(
                format!("导入失败，已回滚（未写入任何条目）：{err}"),
                &dir_text,
                Some(backup_text),
            )
        }
    }
}

/// 在访达中显示（macOS `open -R`；其它平台直接返回 false 由 UI 提示复制路径）。
pub fn reveal(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

fn planned_backup_path(db_path: &Path, now: f64) -> PathBuf {
    let dir = db_path.parent().unwrap_or_else(|| Path::new("."));
    let name = backup_name(now, |candidate| dir.join(candidate).exists());
    dir.join(name)
}

/// 指定目录：本身是包就用它；是根目录就取最新包；没给就用默认根。
pub fn resolve_bundle_dir(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    let root = match explicit {
        Some(path) => path,
        None => default_root().ok_or_else(|| "找不到下载目录，无法定位备份包".to_string())?,
    };
    if root.join(MANIFEST_FILE).is_file() {
        return Ok(root);
    }
    newest_bundle(&root)
        .ok_or_else(|| format!("{} 下没有可导入的 {BUNDLE_PREFIX}-* 备份包", root.display()))
}

/// 根目录下最新的包：目录名带时间戳，按名字倒序即时间倒序。
fn newest_bundle(root: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(BUNDLE_PREFIX)
        })
        .filter(|entry| entry.path().join(MANIFEST_FILE).is_file())
        .map(|entry| entry.path())
        .max()
}

fn read_manifest(dir: &Path) -> Result<ExportManifest, String> {
    let path = dir.join(MANIFEST_FILE);
    let text =
        fs::read_to_string(&path).map_err(|err| format!("读取 {} 失败：{err}", path.display()))?;
    let manifest: ExportManifest =
        serde_json::from_str(&text).map_err(|err| format!("{} 解析失败：{err}", path.display()))?;
    validate(&manifest)?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::{SystemTime, UNIX_EPOCH};

    use yilan_core::clipboard::{ClipDraft, ClipKind};
    use yilan_store::Store;

    use super::super::images;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-clip-backup-{tag}-{nanos}"));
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

    fn text_draft(hash: &str, text: &str) -> ClipDraft {
        ClipDraft {
            kind: ClipKind::Text,
            text: Some(text.to_string()),
            preview: text.to_string(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: hash.to_string(),
            source_bundle_id: Some("com.apple.Terminal".to_string()),
            source_app_name: Some("Terminal".to_string()),
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
        }
    }

    struct Fixture {
        root: PathBuf,
        db_path: PathBuf,
        images_dir: PathBuf,
        store: Store,
    }

    fn fixture(tag: &str) -> Fixture {
        let root = temp_root(tag);
        let db_path = root.join("db").join("clipboard.db");
        let images_dir = root.join("data").join("images");
        fs::create_dir_all(&images_dir).unwrap();
        let store = Store::open(&db_path).expect("打开库");
        Fixture {
            root,
            db_path,
            images_dir,
            store,
        }
    }

    impl Fixture {
        fn env(&self) -> BackupEnv<'_> {
            BackupEnv {
                store: &self.store,
                images_dir: Some(&self.images_dir),
                db_path: Some(&self.db_path),
                image_key: None,
            }
        }

        /// 两条文本 + 一张真图片（原图与缩略图都落盘）。
        fn seed(&self) -> String {
            self.store
                .upsert(&text_draft("h-text-1", "hello yilan"), 100.0)
                .unwrap();
            self.store
                .upsert(&text_draft("h-text-2", "第二条"), 90.0)
                .unwrap();
            let prepared =
                images::prepare(&png_bytes(), &self.images_dir, None).expect("可识别图片");
            let draft = ClipDraft {
                kind: ClipKind::Image,
                text: None,
                preview: prepared.preview.clone(),
                image_file: prepared.file.clone(),
                image_width: Some(prepared.width),
                image_height: Some(prepared.height),
                content_hash: prepared.hash.clone(),
                source_bundle_id: Some("com.apple.screencaptureui".to_string()),
                source_app_name: Some("截图".to_string()),
                truncated: false,
                rtf: None,
                html: None,
                rtf_dropped: false,
            };
            self.store.upsert(&draft, 80.0).unwrap();
            prepared.hash
        }
    }

    #[test]
    fn export_then_delete_then_import_restores_items_and_images() {
        let fx = fixture("roundtrip");
        let image_hash = fx.seed();
        assert_eq!(fx.store.count().unwrap(), 3);

        let export_parent = fx.root.join("Downloads").join("yilan-clipboard");
        let exported = export(&fx.env(), &export_parent, 1_704_135_845.0, false);
        assert!(exported.ok, "{}", exported.message);
        assert_eq!(exported.items, 3);
        assert_eq!(exported.images, 1);
        let bundle = PathBuf::from(&exported.dir);
        assert!(bundle.join(MANIFEST_FILE).is_file());
        let image_row = fx.store.get_by_hash(&image_hash).unwrap().unwrap();
        let image_file = image_row.image_file.clone().unwrap();
        assert!(bundle.join(IMAGES_DIR).join(&image_file).is_file());

        // 删掉 1 条文本 + 1 张图，模拟误删后从备份恢复
        fx.store.delete(&image_row.id).unwrap();
        // 命令层删条目会顺带回收图片文件，这里模拟同一条路径
        images::remove_image_files(&fx.images_dir, &image_hash);
        let text_row = fx.store.get_by_hash("h-text-2").unwrap().unwrap();
        fx.store.delete(&text_row.id).unwrap();
        assert_eq!(fx.store.count().unwrap(), 1);
        assert!(!fx.images_dir.join(&image_file).exists());

        let imported = import(&fx.env(), &bundle, 1_704_135_900.0);
        assert!(imported.ok, "{}", imported.message);
        assert_eq!(imported.imported, 2);
        // 库里还留着 h-text-1，按哈希跳过
        assert_eq!(imported.skipped, 1);
        assert_eq!(imported.images, 1);
        assert_eq!(fx.store.count().unwrap(), 3);
        assert_eq!(
            fx.store
                .get_by_hash("h-text-2")
                .unwrap()
                .unwrap()
                .text
                .as_deref(),
            Some("第二条")
        );

        // 图片文件与缩略图都回到 images 目录：列表卡片直接可预览
        assert!(fx.images_dir.join(&image_file).exists());
        let thumb = fx.images_dir.join(format!("{image_hash}_thumb.png"));
        assert!(thumb.is_file(), "导入时应顺带补缩略图");

        // 自动备份落在库同目录，且能打开读
        let backup_path = imported.backup_path.expect("有备份路径");
        assert!(Path::new(&backup_path).is_file());
        let backup = Store::open(Path::new(&backup_path)).expect("备份可打开");
        assert_eq!(backup.count().unwrap(), 1, "备份是导入前的库状态");
        let _ = fs::remove_dir_all(&fx.root);
    }

    #[test]
    fn importing_same_bundle_twice_adds_no_duplicates() {
        let fx = fixture("idempotent");
        fx.seed();
        let export_parent = fx.root.join("export");
        let exported = export(&fx.env(), &export_parent, 1_704_135_845.0, false);
        assert!(exported.ok);
        let bundle = PathBuf::from(&exported.dir);

        let first = import(&fx.env(), &bundle, 1_704_135_900.0);
        assert!(first.ok);
        assert_eq!(first.imported, 0, "同一库导出后立刻导入，全部按哈希判重");
        assert_eq!(first.skipped, 3);
        assert_eq!(fx.store.count().unwrap(), 3);

        // 删一半再导入第二次：只补回缺的，不产生重复
        let row = fx.store.get_by_hash("h-text-1").unwrap().unwrap();
        fx.store.delete(&row.id).unwrap();
        let second = import(&fx.env(), &bundle, 1_704_135_960.0);
        assert!(second.ok);
        assert_eq!(second.imported, 1);
        assert_eq!(second.skipped, 2);
        assert_eq!(fx.store.count().unwrap(), 3);
        let _ = fs::remove_dir_all(&fx.root);
    }

    #[test]
    fn unknown_schema_is_rejected_without_touching_db() {
        let fx = fixture("schema");
        fx.seed();
        let bundle = fx.root.join("bad-bundle");
        fs::create_dir_all(bundle.join(IMAGES_DIR)).unwrap();
        fs::write(
            bundle.join(MANIFEST_FILE),
            r#"{"schema":99,"items":[{"kind":"text","content_hash":"h-x","preview":"x","text":"x"}]}"#,
        )
        .unwrap();

        let result = import(&fx.env(), &bundle, 1_704_135_900.0);
        assert!(!result.ok);
        assert!(
            result.message.contains("不支持的备份版本"),
            "{}",
            result.message
        );
        assert_eq!(fx.store.count().unwrap(), 3);
        // 校验先于备份：不产生无意义的 backup-*.db
        let backups: Vec<_> = fs::read_dir(fx.db_path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("backup-"))
            .collect();
        assert!(backups.is_empty());
        let _ = fs::remove_dir_all(&fx.root);
    }

    #[test]
    fn second_export_in_same_second_gets_suffix_instead_of_overwrite() {
        let fx = fixture("collision");
        fx.seed();
        let export_parent = fx.root.join("export");
        let first = export(&fx.env(), &export_parent, 1_704_135_845.0, false);
        let second = export(&fx.env(), &export_parent, 1_704_135_845.0, false);
        assert!(first.ok && second.ok);
        assert_ne!(first.dir, second.dir);
        assert!(second.dir.ends_with("-2"));
        assert!(Path::new(&first.dir).join(MANIFEST_FILE).is_file());
        assert!(Path::new(&second.dir).join(MANIFEST_FILE).is_file());
        let _ = fs::remove_dir_all(&fx.root);
    }

    #[test]
    fn preview_reports_counts_backup_path_and_newest_bundle() {
        let fx = fixture("preview");
        fx.seed();
        let export_parent = fx.root.join("export");
        let exported = export(&fx.env(), &export_parent, 1_704_135_845.0, false);
        assert!(exported.ok);

        // 传根目录：自动挑最新包
        let info = preview(&fx.env(), Some(export_parent.clone()), 1_704_135_900.0);
        assert!(info.ok, "{}", info.message);
        assert_eq!(info.dir, exported.dir);
        assert_eq!(info.items, 3);
        assert_eq!(info.images, 1);
        assert!(info.backup_path.contains("backup-"));
        assert!(info.backup_path.ends_with(".db"));

        // 目录不存在：明确失败，不 panic
        let missing = preview(&fx.env(), Some(fx.root.join("nope")), 1_704_135_900.0);
        assert!(!missing.ok);
        assert!(missing.message.contains("没有可导入"));
        let _ = fs::remove_dir_all(&fx.root);
    }

    #[test]
    fn export_skips_secret_unless_included_and_import_keeps_flag() {
        let fx = fixture("secret-export");
        fx.seed();
        let row = fx.store.get_by_hash("h-text-1").unwrap().unwrap();
        fx.store.set_secret(&row.id, true).unwrap();
        let parent = fx.root.join("out");

        let skipped = export(&fx.env(), &parent, 1_704_135_845.0, false);
        assert!(skipped.ok, "{}", skipped.message);
        assert_eq!(skipped.items, 2);
        assert_eq!(skipped.images, 1);
        assert!(skipped.message.contains("跳过敏感 1 条"));
        let manifest: ExportManifest = serde_json::from_str(
            &fs::read_to_string(Path::new(&skipped.dir).join(MANIFEST_FILE)).unwrap(),
        )
        .unwrap();
        assert!(manifest
            .items
            .iter()
            .all(|item| item.content_hash != "h-text-1"));

        let included = export(&fx.env(), &parent, 1_704_135_846.0, true);
        assert!(included.ok, "{}", included.message);
        assert_eq!(included.items, 3);
        let manifest: ExportManifest = serde_json::from_str(
            &fs::read_to_string(Path::new(&included.dir).join(MANIFEST_FILE)).unwrap(),
        )
        .unwrap();
        assert!(manifest
            .items
            .iter()
            .any(|item| item.content_hash == "h-text-1" && item.is_secret));

        // 导回新库：is_secret 保留。
        let target = fixture("secret-import");
        let result = import(&target.env(), Path::new(&included.dir), 1_704_135_847.0);
        assert!(result.ok, "{}", result.message);
        let imported = target.store.get_by_hash("h-text-1").unwrap().unwrap();
        assert!(imported.is_secret);
        let _ = fs::remove_dir_all(&fx.root);
        let _ = fs::remove_dir_all(&target.root);
    }
}
