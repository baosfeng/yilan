//! 图片 OCR 后台队列（M16.1）：有界队列 + 单 worker，失败最多重试 1 次。
//!
//! 入队判定走 `yilan_core::clipboard::ocr` 的纯函数；平台识别走 `yilan_platform::ocr`。
//! 这里只做业务编排：原子认领 → 非阻塞入队 → 识别 → 回写 → 发出数据变更事件。

use std::sync::mpsc::sync_channel;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tauri::AppHandle;
use yilan_core::clipboard::{retry_allowed, should_enqueue, ClipKind, ClipRow, OcrState};

use super::{emit_changed, ClipboardState};

/// 有界队列容量：满了就回滚认领，采集不被 OCR 阻塞。
pub const OCR_QUEUE_CAPACITY: usize = 32;
/// 首次失败后重试前的短退避。
const OCR_RETRY_DELAY_MS: u64 = 150;
pub const CHANGED_REASON_OCR: &str = yilan_core::clipboard::model::reason::OCR;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrJob {
    pub id: String,
    /// `images_dir` 下的裸文件名（来自行里的 `image_file`）。
    pub file: String,
}

/// 是否具备入队条件（纯判定，便于单测）：图片、有文件、开关开、状态 none / failed。
pub fn eligible(kind: ClipKind, image_file: Option<&str>, state: OcrState, enabled: bool) -> bool {
    kind == ClipKind::Image
        && image_file.is_some_and(|file| !file.is_empty())
        && should_enqueue(state, enabled)
}

/// 启动单 worker：先清理崩溃遗留的 pending，再注册有界队列发送端。
pub fn start(app: AppHandle, state: Arc<ClipboardState>) {
    if let Some(store) = state.store.as_ref() {
        if let Err(err) = store.reset_stale_ocr() {
            eprintln!("yilan: OCR 遗留 pending 清理失败 {err}");
        }
    }
    let (tx, rx) = sync_channel::<OcrJob>(OCR_QUEUE_CAPACITY);
    let _ = state.ocr_tx.set(tx);
    thread::spawn(move || {
        for job in rx {
            run_job(&app, &state, &job);
        }
    });
}

/// 采集 upsert 成功后调用：原子认领状态并尝试非阻塞入队。
pub fn enqueue_after_capture(state: &ClipboardState, row: &ClipRow) {
    let enabled = state.settings.current().clipboard.image_ocr_enabled;
    if !eligible(row.kind, row.image_file.as_deref(), row.ocr_state, enabled) {
        return;
    }
    let Some(file) = row.image_file.clone() else {
        return;
    };
    let Some(store) = state.store.as_ref() else {
        return;
    };
    match store.claim_ocr(&row.id) {
        Ok(true) => {}
        Ok(false) => return, // 已有 done / pending：不重跑
        Err(err) => {
            eprintln!("yilan: OCR 认领失败 {err}");
            return;
        }
    }
    let Some(tx) = state.ocr_tx.get() else {
        let _ = store.release_ocr_claim(&row.id);
        return;
    };
    if !matches!(
        tx.try_send(OcrJob {
            id: row.id.clone(),
            file
        }),
        Ok(())
    ) {
        // 队列已满或 worker 已退出：回滚为 none，下次复制可再试，不阻塞采集。
        let _ = store.release_ocr_claim(&row.id);
    }
}

fn run_job(app: &AppHandle, state: &ClipboardState, job: &OcrJob) {
    let Some(dir) = state.images_dir.as_deref() else {
        record_failure(app, state, &job.id);
        return;
    };
    let path = dir.join(&job.file);
    // 加密图片：recognize_png 只收路径，先解到 0600 临时文件，识别完立即删。
    let mut temp: Option<std::path::PathBuf> = None;
    let recognize_path = if super::images::is_sealed_file(&path) {
        match super::images::read_plain(&path, state.image_key().as_ref()) {
            Ok(bytes) => match write_private_temp(&job.id, &bytes) {
                Ok(tmp) => {
                    temp = Some(tmp.clone());
                    tmp
                }
                Err(err) => {
                    eprintln!("yilan: OCR 临时图片写入失败 {err}");
                    record_failure(app, state, &job.id);
                    return;
                }
            },
            Err(err) => {
                eprintln!("yilan: OCR 图片解密失败（{err}）");
                record_failure(app, state, &job.id);
                return;
            }
        }
    } else {
        path.clone()
    };
    let mut attempts: u32 = 0;
    let output = loop {
        let result = yilan_platform::ocr::recognize_png(&recognize_path);
        attempts += 1;
        match result {
            Ok(output) => break Some(output),
            Err(err) => {
                if retry_allowed(attempts) {
                    thread::sleep(Duration::from_millis(OCR_RETRY_DELAY_MS));
                    continue;
                }
                eprintln!("yilan: 图片 OCR 失败（尝试 {attempts} 次）{err}");
                break None;
            }
        }
    };
    if let Some(tmp) = temp {
        let _ = std::fs::remove_file(tmp);
    }
    match output {
        Some(output) => {
            let text = yilan_core::clipboard::normalize_ocr_text(&output.text);
            record_success(app, state, &job.id, text.as_deref());
        }
        None => record_failure(app, state, &job.id),
    }
}

fn write_private_temp(id: &str, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("yilan-ocr-{id}-{nanos}.png"));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|err| format!("写入 OCR 临时图片失败：{err}"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|err| format!("写入 OCR 临时图片失败：{err}"))?;
    Ok(path)
}

fn record_success(app: &AppHandle, state: &ClipboardState, id: &str, text: Option<&str>) {
    if let Some(store) = state.store.as_ref() {
        if let Err(err) = store.finish_ocr(id, text) {
            eprintln!("yilan: OCR 回写失败 {err}");
        }
        emit_changed(app, CHANGED_REASON_OCR, store.count().unwrap_or(0));
    }
}

fn record_failure(app: &AppHandle, state: &ClipboardState, id: &str) {
    if let Some(store) = state.store.as_ref() {
        if let Err(err) = store.fail_ocr(id) {
            eprintln!("yilan: OCR 失败状态回写失败 {err}");
        }
        emit_changed(app, CHANGED_REASON_OCR, store.count().unwrap_or(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligibility_needs_image_file_enabled_and_retryable_state() {
        assert!(eligible(
            ClipKind::Image,
            Some("a.png"),
            OcrState::None,
            true
        ));
        assert!(eligible(
            ClipKind::Image,
            Some("a.png"),
            OcrState::Failed,
            true
        ));
        assert!(!eligible(
            ClipKind::Image,
            Some("a.png"),
            OcrState::Pending,
            true
        ));
        assert!(!eligible(
            ClipKind::Image,
            Some("a.png"),
            OcrState::Done,
            true
        ));
        assert!(!eligible(
            ClipKind::Image,
            Some("a.png"),
            OcrState::None,
            false
        ));
        assert!(!eligible(ClipKind::Image, None, OcrState::None, true));
        assert!(!eligible(
            ClipKind::Text,
            Some("a.png"),
            OcrState::None,
            true
        ));
        assert!(!eligible(
            ClipKind::File,
            Some("a.png"),
            OcrState::None,
            true
        ));
    }
}
