//! G9-B 静态加密的生命周期编排（桌面层）：设置 / 修改 / 清除口令与解锁时重封装数据库与图片。
//!
//! 不变量：口令存在 ⇔ 数据库（SQLCipher）与图片文件（AES-256-GCM）都是密文。
//! 顺序固定为「先动图片（可回退）→ 重封装数据库（导出 + 校验 + 原子换入，旧库备份）→ 落口令文件」；
//! 任一步失败按相反顺序回退，并在返回值里给中文原因。口令文件与 verifier 由 `yilan-store::lock` 管。

use yilan_core::clipboard::lock::passcode_problem;
use yilan_core::clipboard::ClipLockResult;

use super::{images, ClipboardState};

/// 设置（首次）或修改口令：旧口令校验走同一退避闸门。
pub fn set_passcode(state: &ClipboardState, current: &str, next: &str, now: f64) -> ClipLockResult {
    let _op = state.cipher_op.lock();
    if let Some(problem) = passcode_problem(next) {
        return ClipLockResult::failed(problem, 0);
    }
    let Some(passcode_store) = state.lock.passcode_store() else {
        return ClipLockResult::failed("无法确定口令存储位置", 0);
    };
    let had_passcode = passcode_store.exists();
    let old_key = if had_passcode {
        match state.lock.verify_current_key(current, now) {
            Ok(key) => Some(key),
            Err(error) => return error,
        }
    } else {
        None
    };
    let Some(store) = state.store.as_ref() else {
        return ClipLockResult::failed("历史暂不可用", 0);
    };
    // 锁定态下改口令：当前口令已经验过，先用旧 key 打开连接再重封装。
    if store.is_encrypted() && !store.is_open() {
        let Some(old) = old_key.as_ref() else {
            return ClipLockResult::failed("已锁定，请先解锁", 0);
        };
        if let Err(err) = store.unlock_with_key(old.db()) {
            return ClipLockResult::failed(format!("数据库无法用当前口令打开：{err}"), 0);
        }
    }
    let pending = match passcode_store.stage(next) {
        Ok(pending) => pending,
        Err(err) => return ClipLockResult::failed(err, 0),
    };
    let new_key = pending.keys;
    let dir = state.images_dir.as_deref();

    // 1) 旧图用旧 key 解成明文（明文读路径兼容混合态，失败时库尚未动）。
    if let (Some(old), Some(dir)) = (old_key.as_ref(), dir) {
        if let Err(err) = images::decrypt_existing(dir, old.image()) {
            return ClipLockResult::failed(format!("图片解密失败，口令未修改：{err}"), 0);
        }
    }
    // 2) 重封装数据库（旧库备份保留；失败自动恢复旧连接）。
    if let Err(err) = store.rewrap(Some(new_key.db())) {
        restore_images(dir, old_key.as_ref());
        return ClipLockResult::failed(format!("数据库加密失败，已回退：{err}"), 0);
    }
    // 3) 新口令文件落盘（原子替换）；失败把数据库重封装回旧状态。
    if let Err(err) = pending.commit() {
        let rollback = match old_key.as_ref() {
            Some(old) => store.rewrap(Some(old.db())),
            None => store.rewrap(None),
        };
        restore_images(dir, old_key.as_ref());
        return match rollback {
            Ok(_) => ClipLockResult::failed(format!("写入口令文件失败，已回退：{err}"), 0),
            Err(rollback_err) => ClipLockResult::failed(
                format!("写入口令文件失败，回退也失败（旧库备份已保留）：{err} / {rollback_err}"),
                0,
            ),
        };
    }
    // 4) 新 key 加密图片；半途失败下次解锁 / 启用时幂等补加密（明文文件仍可读）。
    let mut warning = "";
    if let Some(dir) = dir {
        if let Err(err) = images::encrypt_existing(dir, new_key.image()) {
            eprintln!("yilan: 图片加密未完成（下次解锁补加密）：{err}");
            warning = "；部分图片将在下次解锁时补加密";
        }
    }
    if let Ok(mut slot) = state.keys.lock() {
        *slot = Some(new_key);
    }
    state.lock.accept_unlocked(now);
    set_lock_enabled(state, true);
    ClipLockResult::ok(format!(
        "{}，剪贴板数据已加密{warning}",
        if had_passcode {
            "口令已修改"
        } else {
            "口令已设置"
        }
    ))
}

/// 清除口令：验当前口令 → 图片 / 数据库解密为明文 → 删除口令文件；失败回滚到加密态。
pub fn clear_passcode(state: &ClipboardState, current: &str, now: f64) -> ClipLockResult {
    let _op = state.cipher_op.lock();
    let Some(passcode_store) = state.lock.passcode_store() else {
        return ClipLockResult::failed("未设置口令", 0);
    };
    if !passcode_store.exists() {
        state.lock.accept_unlocked(now);
        return ClipLockResult::ok("未设置口令");
    }
    let old_key = match state.lock.verify_current_key(current, now) {
        Ok(key) => key,
        Err(error) => return error,
    };
    let Some(store) = state.store.as_ref() else {
        return ClipLockResult::failed("历史暂不可用", 0);
    };
    // 锁定态下清除口令：当前口令已经验过，先用旧 key 打开连接再解密。
    if store.is_encrypted() && !store.is_open() {
        if let Err(err) = store.unlock_with_key(old_key.db()) {
            return ClipLockResult::failed(format!("数据库无法用当前口令打开：{err}"), 0);
        }
    }
    let dir = state.images_dir.as_deref();
    if let Some(dir) = dir {
        if let Err(err) = images::decrypt_existing(dir, old_key.image()) {
            return ClipLockResult::failed(format!("图片解密失败，已取消：{err}"), 0);
        }
    }
    if let Err(err) = store.rewrap(None) {
        reencrypt_images(dir, old_key.image());
        return ClipLockResult::failed(format!("数据库解密失败，已回退：{err}"), 0);
    }
    if let Err(err) = passcode_store.clear() {
        let _ = store.rewrap(Some(old_key.db()));
        reencrypt_images(dir, old_key.image());
        return ClipLockResult::failed(format!("删除口令文件失败，已回退：{err}"), 0);
    }
    if let Ok(mut slot) = state.keys.lock() {
        *slot = None;
    }
    state.lock.accept_unlocked(now);
    set_lock_enabled(state, false);
    ClipLockResult::ok("口令已清除，剪贴板数据已解密为明文")
}

/// 解锁：校验口令（走退避闸门）→ 用派生 key 重开加密库 → 补加密迁移中断遗留的明文图片。
pub fn unlock(state: &ClipboardState, passcode: &str, now: f64) -> ClipLockResult {
    let _op = state.cipher_op.lock();
    let (result, key) = state.lock.unlock_with_key(passcode, now);
    if !result.ok {
        return result;
    }
    let Some(key) = key else {
        // LockRuntime 认为未锁但加密库仍未打开：口令文件缺失 / 状态不同步，不能假装解锁成功。
        let still_sealed = state
            .store
            .as_ref()
            .is_some_and(|store| store.is_encrypted() && !store.is_open());
        if still_sealed {
            return ClipLockResult::failed("口令文件缺失，无法解锁加密数据库", 0);
        }
        return result;
    };
    match state.open_storage(&key) {
        Ok(()) => result,
        Err(err) => {
            state.lock.relock();
            ClipLockResult::failed(err, 0)
        }
    }
}

fn restore_images(dir: Option<&std::path::Path>, old_key: Option<&yilan_store::lock::ClipKey>) {
    if let (Some(dir), Some(old_key)) = (dir, old_key) {
        reencrypt_images(Some(dir), old_key.image());
    }
}

fn reencrypt_images(dir: Option<&std::path::Path>, key: &[u8; 32]) {
    if let Some(dir) = dir {
        if let Err(err) = images::encrypt_existing(dir, key) {
            eprintln!("yilan: 回退时图片重新加密未完成：{err}");
        }
    }
}

/// 加密与口令锁定绑定：口令存在即 lockEnabled=true（UI 的开关因此保持开启）。
fn set_lock_enabled(state: &ClipboardState, enabled: bool) {
    let mut clipboard = state.clip_settings();
    if clipboard.lock_enabled != enabled {
        clipboard.lock_enabled = enabled;
        state.settings.update_clipboard(clipboard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsStore;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use yilan_core::clipboard::{ClipDraft, ClipKind};
    use yilan_store::cipher as store_cipher;
    use yilan_store::Store;

    const MARKER: &str = "G9B-SECRET-LIFECYCLE-4c1f";
    const PASS: &str = "test-pass-1234";

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "yilan-g9b-{tag}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn state_at(dir: &Path) -> Arc<ClipboardState> {
        let settings = Arc::new(SettingsStore::at(Some(dir.join("settings.json"))));
        ClipboardState::from_paths(
            settings,
            Some(dir.join("clipboard.db")),
            Some(dir.join("images")),
            Some(dir.join("clipboard-lock.json")),
            150,
        )
    }

    fn text_draft() -> ClipDraft {
        ClipDraft {
            kind: ClipKind::Text,
            text: Some(format!("{MARKER} 第二行")),
            preview: MARKER.to_string(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: "hash-text".to_string(),
            source_bundle_id: None,
            source_app_name: Some("Terminal".to_string()),
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
        }
    }

    fn png_bytes() -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(9, 7, image::Rgba([10, 120, 220, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    /// 明文态写入一条文本 + 一张真图片，返回原图字节。
    fn seed(state: &ClipboardState) -> Vec<u8> {
        let store = state.store.as_ref().expect("库已打开");
        store.upsert(&text_draft(), 1.0).unwrap();
        let bytes = png_bytes();
        let prepared = images::prepare(&bytes, state.images_dir.as_deref().unwrap(), None)
            .expect("可识别 PNG");
        let draft = ClipDraft {
            kind: ClipKind::Image,
            text: None,
            preview: prepared.preview.clone(),
            image_file: prepared.file.clone(),
            image_width: Some(prepared.width),
            image_height: Some(prepared.height),
            content_hash: prepared.hash.clone(),
            source_bundle_id: None,
            source_app_name: Some("Preview".to_string()),
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
        };
        store.upsert(&draft, 2.0).unwrap();
        bytes
    }

    fn image_files(state: &ClipboardState) -> Vec<PathBuf> {
        fs::read_dir(state.images_dir.as_deref().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect()
    }

    #[test]
    fn passcode_encrypts_db_and_images_and_unlocks_after_restart() {
        let dir = temp_dir("lifecycle");
        let state = state_at(&dir);
        let store = state.store.as_ref().unwrap().clone();
        let image_bytes = seed(&state);
        let now = crate::clipboard::now_secs();

        let result = set_passcode(&state, "", PASS, now);
        assert!(result.ok, "{}", result.message);
        assert!(store.is_encrypted());
        assert!(store_cipher::is_encrypted_db(&dir.join("clipboard.db")));
        // 迁移前明文备份：路径可读、用明文 Store 可打开。
        let backup = state.encryption_backup().expect("明文备份路径");
        assert!(Path::new(&backup).is_file());
        assert!(backup.contains("pre-encrypt"));
        let plain = Store::open(Path::new(&backup)).unwrap();
        assert!(plain.get_by_hash("hash-text").unwrap().is_some());

        // 真实文件取证：db / wal / shm 搜不到明文标记；图片密文无法被普通解码器/查看器识别。
        for name in ["clipboard.db", "clipboard.db-wal", "clipboard.db-shm"] {
            if let Ok(bytes) = fs::read(dir.join(name)) {
                assert!(!bytes
                    .windows(MARKER.len())
                    .any(|window| window == MARKER.as_bytes()));
            }
        }
        let files = image_files(&state);
        assert!(!files.is_empty());
        for path in &files {
            let bytes = fs::read(path).unwrap();
            assert!(store_cipher::is_sealed(&bytes), "图片应封口 {path:?}");
            assert!(
                image::load_from_memory(&bytes).is_err(),
                "普通解码器必须失败"
            );
        }
        // 加密态下条目不下发密文文件路径（缩略图走 data URI）。
        let img_row = store
            .all_rows()
            .unwrap()
            .into_iter()
            .find(|row| row.kind == ClipKind::Image)
            .unwrap();
        let item = state.item(&img_row);
        assert!(item.image_path.is_none());
        assert!(item.thumb_path.is_none());
        let original = state
            .images_dir
            .as_deref()
            .unwrap()
            .join(img_row.image_file.as_deref().unwrap());
        let thumb = state
            .images_dir
            .as_deref()
            .unwrap()
            .join(format!("{}_thumb.png", img_row.content_hash));
        let uri =
            images::thumbnail_data_uri(&original, &thumb, &state.image_key().unwrap()).unwrap();
        assert!(uri.starts_with("data:image/png;base64,"));

        // 锁定：连接与 key 都丢掉；错口令拒绝且不写盘；正口令可读。
        state.lock.lock_now(true, 300, now);
        let locked = state.lock_status();
        assert!(locked.locked && locked.encrypted);
        assert!(!store.is_open());
        assert!(state.image_key().is_none());
        assert!(store.get_by_hash("hash-text").is_err());
        let before = fs::read(dir.join("clipboard.db")).unwrap();
        let wrong = unlock(&state, "wrong-pass", crate::clipboard::now_secs());
        assert!(!wrong.ok);
        assert!(!store.is_open());
        assert!(state.image_key().is_none());
        assert_eq!(fs::read(dir.join("clipboard.db")).unwrap(), before);
        let ok = unlock(&state, PASS, crate::clipboard::now_secs());
        assert!(ok.ok, "{}", ok.message);
        assert!(store.is_open());
        assert!(state.image_key().is_some());
        assert_eq!(
            store
                .get_by_hash("hash-text")
                .unwrap()
                .unwrap()
                .text
                .as_deref(),
            Some(format!("{MARKER} 第二行").as_str())
        );
        assert_eq!(
            images::read_plain(&original, state.image_key().as_ref()).unwrap(),
            image_bytes
        );
        drop(state);

        // 重启（新状态实例）：仍需解锁；解锁后文本 / 图片可读。
        let restarted = state_at(&dir);
        assert!(restarted.lock_status().locked);
        let store2 = restarted.store.as_ref().unwrap().clone();
        assert!(!store2.is_open());
        assert!(restarted.image_key().is_none());
        assert!(!unlock(&restarted, "wrong-pass", crate::clipboard::now_secs()).ok);
        assert!(unlock(&restarted, PASS, crate::clipboard::now_secs()).ok);
        assert_eq!(store2.count().unwrap(), 2);
        let row = store2
            .all_rows()
            .unwrap()
            .into_iter()
            .find(|row| row.kind == ClipKind::Image)
            .unwrap();
        let original = restarted
            .images_dir
            .as_deref()
            .unwrap()
            .join(row.image_file.as_deref().unwrap());
        assert_eq!(
            images::read_plain(&original, restarted.image_key().as_ref()).unwrap(),
            image_bytes
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn change_then_clear_passcode_reencrypts_and_restores_plaintext() {
        let dir = temp_dir("rotate");
        let state = state_at(&dir);
        let store = state.store.as_ref().unwrap().clone();
        let image_bytes = seed(&state);
        let now = crate::clipboard::now_secs();
        assert!(set_passcode(&state, "", PASS, now).ok);

        let changed = set_passcode(&state, PASS, "next-pass-5678", now);
        assert!(changed.ok, "{}", changed.message);
        assert!(store.is_encrypted());
        // 旧口令不再能解锁；新口令可以，数据（文本 + 图片）完整。
        state.lock.lock_now(true, 300, now);
        assert!(state.lock_status().locked);
        assert!(!unlock(&state, PASS, crate::clipboard::now_secs()).ok);
        assert!(unlock(&state, "next-pass-5678", crate::clipboard::now_secs()).ok);
        assert_eq!(store.count().unwrap(), 2);
        let row = store
            .all_rows()
            .unwrap()
            .into_iter()
            .find(|row| row.kind == ClipKind::Image)
            .unwrap();
        let original = state
            .images_dir
            .as_deref()
            .unwrap()
            .join(row.image_file.as_deref().unwrap());
        assert_eq!(
            images::read_plain(&original, state.image_key().as_ref()).unwrap(),
            image_bytes
        );

        // 错口令清除被拒且仍是密文；正口令清除 → 库 / 图片回到明文可读。
        let bad = clear_passcode(&state, PASS, crate::clipboard::now_secs());
        assert!(!bad.ok);
        assert!(store.is_encrypted());
        let cleared = clear_passcode(&state, "next-pass-5678", crate::clipboard::now_secs());
        assert!(cleared.ok, "{}", cleared.message);
        assert!(!store.is_encrypted());
        assert!(!store_cipher::is_encrypted_db(&dir.join("clipboard.db")));
        assert!(state.image_key().is_none());
        for path in image_files(&state) {
            let bytes = fs::read(&path).unwrap();
            assert!(!store_cipher::is_sealed(&bytes), "清除口令后图片应回到明文");
            assert!(image::load_from_memory(&bytes).is_ok());
        }
        drop(state);
        let plain = Store::open(&dir.join("clipboard.db")).unwrap();
        assert_eq!(plain.count().unwrap(), 2);
        assert_eq!(
            plain
                .get_by_hash("hash-text")
                .unwrap()
                .unwrap()
                .text
                .as_deref(),
            Some(format!("{MARKER} 第二行").as_str())
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plaintext_image_left_by_interrupted_migration_is_reencrypted_on_unlock() {
        let dir = temp_dir("resume");
        let state = state_at(&dir);
        seed(&state);
        let now = crate::clipboard::now_secs();
        assert!(set_passcode(&state, "", PASS, now).ok);
        let original = image_files(&state)
            .into_iter()
            .find(|path| !path.to_string_lossy().ends_with("_thumb.png"))
            .unwrap();
        // 模拟崩溃后遗留明文图片（读者兼容明文）。
        let plain = images::read_plain(&original, state.image_key().as_ref()).unwrap();
        fs::write(&original, &plain).unwrap();
        assert!(!images::is_sealed_file(&original));
        state.lock.lock_now(true, 300, now);
        assert!(state.lock_status().locked);
        assert!(unlock(&state, PASS, crate::clipboard::now_secs()).ok);
        assert!(images::is_sealed_file(&original), "解锁时补加密");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_is_plaintext_only_when_unlocked_and_import_into_encrypted_store_is_sealed() {
        use crate::clipboard::backup::{self, BackupEnv};
        let dir = temp_dir("export");
        let state = state_at(&dir);
        seed(&state);
        let now = crate::clipboard::now_secs();
        assert!(set_passcode(&state, "", PASS, now).ok);
        let key = state.image_key().unwrap();
        let store = state.store.as_ref().unwrap();
        let env = BackupEnv {
            store,
            images_dir: state.images_dir.as_deref(),
            db_path: None,
            image_key: Some(&key),
        };
        let exported = backup::export(&env, &dir.join("exports"), now, true);
        assert!(exported.ok, "{}", exported.message);
        assert_eq!(exported.items, 2);
        assert_eq!(exported.images, 1);
        let bundle = PathBuf::from(&exported.dir);
        // 导出包是明文（解锁态产物）：items.json 有正文，包内图片可被普通解码器读取。
        assert!(fs::read_to_string(bundle.join("items.json"))
            .unwrap()
            .contains(MARKER));
        let exported_image = fs::read_dir(bundle.join("images"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(!store_cipher::is_sealed(
            &fs::read(&exported_image).unwrap()
        ));
        assert!(image::load_from_memory(&fs::read(&exported_image).unwrap()).is_ok());

        // 导入到另一个已加密库：图片 / 缩略图落盘即密文，条目可读；导入前备份也是密文。
        let dir2 = temp_dir("import");
        let target = state_at(&dir2);
        assert!(set_passcode(&target, "", PASS, now).ok);
        let key2 = target.image_key().unwrap();
        let store2 = target.store.as_ref().unwrap();
        let env2 = BackupEnv {
            store: store2,
            images_dir: target.images_dir.as_deref(),
            db_path: Some(&dir2.join("clipboard.db")),
            image_key: Some(&key2),
        };
        let imported = backup::import(&env2, &bundle, now);
        assert!(imported.ok, "{}", imported.message);
        assert_eq!(imported.imported, 2);
        assert_eq!(store2.count().unwrap(), 2);
        let backup_path = imported.backup_path.expect("导入前备份");
        assert!(store_cipher::is_encrypted_db(Path::new(&backup_path)));
        let img_row = store2
            .all_rows()
            .unwrap()
            .into_iter()
            .find(|row| row.kind == ClipKind::Image)
            .unwrap();
        let target_dir = target.images_dir.as_deref().unwrap();
        let target_image = target_dir.join(img_row.image_file.as_deref().unwrap());
        let target_thumb = target_dir.join(format!("{}_thumb.png", img_row.content_hash));
        for path in [target_image, target_thumb] {
            let bytes = fs::read(&path).unwrap();
            assert!(store_cipher::is_sealed(&bytes), "导入后应为密文 {path:?}");
            assert!(image::load_from_memory(&bytes).is_err());
        }
        // secret 标记随导入保留（回归）。
        let imported_text = store2.get_by_hash("hash-text").unwrap().unwrap();
        assert!(!imported_text.is_secret);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }
}
