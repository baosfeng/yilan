//! 抓屏：一期走 `screencapture -x -R` 子进程（契约 §5 降级优先级第 ① 档）。
//!
//! 实测口径（M6 真机）：`-R` 的 x/y 向下取整、右/下边向上取整；
//! 负坐标只要与某块屏相交就可用，超出部分自动裁到屏内；完全不相交时退出码 1 且不落文件；
//! 2x 屏输出像素 = 点 × 2。像素尺寸以实际解码结果为准，不猜缩放比。

use std::fmt;

use super::geometry::SnipRect;

/// 抓屏失败原因（IPC 用 `code()` 映射，不把文案当契约）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// 未授予屏幕录制权限。
    PermissionDenied,
    /// 没有可用屏幕。
    NoDisplays,
    /// 指定的 display 不存在（或选区与它不相交）。
    DisplayUnavailable(u32),
    /// 其它失败（子进程错误 / 解码失败 / 超时）。
    Failed(String),
}

impl CaptureError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission_denied",
            Self::NoDisplays => "no_displays",
            Self::DisplayUnavailable(_) => "display_unavailable",
            Self::Failed(_) => "failed",
        }
    }
}

impl fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied => write!(formatter, "没有屏幕录制权限"),
            Self::NoDisplays => write!(formatter, "没有可用屏幕"),
            Self::DisplayUnavailable(id) => write!(formatter, "屏幕 {id} 不可用"),
            Self::Failed(reason) => write!(formatter, "抓屏失败：{reason}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// 一次抓屏结果：PNG 原字节 + RGBA 像素 + 像素尺寸。
#[derive(Clone, Debug)]
pub struct CapturedImage {
    pub png: Vec<u8>,
    pub rgba: Vec<u8>,
    pub pixel_w: u32,
    pub pixel_h: u32,
}

/// 子进程超时（契约：5s）。
pub const CAPTURE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// 选区与屏幕相交后取整；小于 1pt 视为失败。
pub fn clip_rect(
    rect: &SnipRect,
    display: &super::display::DisplayInfo,
) -> Result<SnipRect, CaptureError> {
    let clipped = rect
        .intersection(&display.frame)
        .ok_or(CaptureError::DisplayUnavailable(display.id))?;
    let integral = clipped.integral();
    if integral.w < 1.0 || integral.h < 1.0 {
        return Err(CaptureError::Failed("选区小于 1pt".to_string()));
    }
    Ok(integral)
}

/// `screencapture` 参数拼装（纯函数：整数点、负坐标原样）。
pub fn region_args(rect: &SnipRect, output: &std::path::Path) -> Vec<String> {
    let integral = rect.integral();
    let region = format!(
        "{},{},{},{}",
        integral.x as i64, integral.y as i64, integral.w as i64, integral.h as i64
    );
    vec![
        "-x".to_string(),
        "-R".to_string(),
        region,
        "-t".to_string(),
        "png".to_string(),
        output.to_string_lossy().into_owned(),
    ]
}

/// 子进程失败 → 领域错误（纯函数，单测覆盖典型 stderr）。
pub fn map_failure(stderr: &str) -> CaptureError {
    let text = stderr.trim();
    let lower = text.to_ascii_lowercase();
    let permission_markers = [
        "permission",
        "not permitted",
        "declined",
        "not authorized",
        "screen recording",
    ];
    if permission_markers
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return CaptureError::PermissionDenied;
    }
    if lower.contains("does not intersect") || lower.contains("valid rect") {
        return CaptureError::Failed("选区不在任何屏幕范围内".to_string());
    }
    if text.is_empty() {
        return CaptureError::Failed("screencapture 失败且无错误输出".to_string());
    }
    CaptureError::Failed(text.lines().last().unwrap_or(text).to_string())
}
#[cfg(target_os = "macos")]
mod imp {
    use std::fs;
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    use super::{
        clip_rect, map_failure, region_args, CaptureError, CapturedImage, CAPTURE_TIMEOUT,
    };
    use crate::snip::display::{list_displays, DisplayInfo};
    use crate::snip::geometry::SnipRect;
    use crate::snip::permission;

    static SERIAL: AtomicU64 = AtomicU64::new(0);

    fn temp_path(extension: &str) -> PathBuf {
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let name = format!("yilan-snip-{}-{serial}-{nanos}", std::process::id());
        std::env::temp_dir().join(format!("{name}.{extension}"))
    }

    /// stderr 落临时文件（避免管道阻塞），最长等 5s 后 kill。
    fn run(args: &[String], err_path: &Path) -> Result<(), CaptureError> {
        let stderr = fs::File::create(err_path)
            .map_err(|error| CaptureError::Failed(format!("建临时文件失败：{error}")))?;
        let mut child = Command::new("screencapture")
            .args(args)
            .stderr(Stdio::from(stderr))
            .spawn()
            .map_err(|error| CaptureError::Failed(format!("启动 screencapture 失败：{error}")))?;
        let deadline = Instant::now() + CAPTURE_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let stderr = fs::read_to_string(err_path).unwrap_or_default();
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(map_failure(&stderr))
                    };
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let seconds = CAPTURE_TIMEOUT.as_secs();
                        return Err(CaptureError::Failed(format!(
                            "screencapture 超时（{seconds}s）"
                        )));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(error) => {
                    return Err(CaptureError::Failed(format!(
                        "等待 screencapture 失败：{error}"
                    )));
                }
            }
        }
    }

    fn decode(png: &[u8]) -> Result<CapturedImage, CaptureError> {
        let reader = image::ImageReader::new(Cursor::new(png))
            .with_guessed_format()
            .map_err(|error| CaptureError::Failed(format!("识别图片格式失败：{error}")))?;
        let image = reader
            .decode()
            .map_err(|error| CaptureError::Failed(format!("解码截图失败：{error}")))?;
        let rgba = image.to_rgba8();
        let (pixel_w, pixel_h) = rgba.dimensions();
        Ok(CapturedImage {
            png: png.to_vec(),
            rgba: rgba.into_raw(),
            pixel_w,
            pixel_h,
        })
    }

    fn display_for(display_id: u32) -> Result<DisplayInfo, CaptureError> {
        let displays = list_displays();
        if displays.is_empty() {
            return Err(CaptureError::NoDisplays);
        }
        displays
            .into_iter()
            .find(|display| display.id == display_id)
            .ok_or(CaptureError::DisplayUnavailable(display_id))
    }

    pub fn capture(display_id: u32, rect: &SnipRect) -> Result<CapturedImage, CaptureError> {
        if !permission::screen_recording_granted() {
            return Err(CaptureError::PermissionDenied);
        }
        let display = display_for(display_id)?;
        let clipped = clip_rect(rect, &display)?;
        let output = temp_path("png");
        let err_path = temp_path("log");
        // 失败可能留残缺文件：先删再跑，成功后读回并清掉。
        let _ = fs::remove_file(&output);
        let args = region_args(&clipped, &output);
        let result = run(&args, &err_path);
        let bytes = fs::read(&output);
        let _ = fs::remove_file(&output);
        let _ = fs::remove_file(&err_path);
        result?;
        let bytes =
            bytes.map_err(|error| CaptureError::Failed(format!("读取截图失败：{error}")))?;
        if bytes.is_empty() {
            return Err(CaptureError::Failed("screencapture 输出为空".to_string()));
        }
        decode(&bytes)
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::{CaptureError, CapturedImage};
    use crate::snip::geometry::SnipRect;

    pub fn capture(_display_id: u32, _rect: &SnipRect) -> Result<CapturedImage, CaptureError> {
        Err(CaptureError::Failed("当前平台暂不支持截图".to_string()))
    }
}

/// 按屏幕 + 全局点矩形抓屏；返回 PNG 与 RGBA 像素。
pub fn capture_region(display_id: u32, rect: &SnipRect) -> Result<CapturedImage, CaptureError> {
    imp::capture(display_id, rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snip::display::DisplayInfo;

    fn retina() -> DisplayInfo {
        DisplayInfo {
            id: 1,
            frame: SnipRect::new(0.0, 0.0, 1512.0, 982.0),
            pixel_w: 3024,
            pixel_h: 1964,
        }
    }

    #[test]
    fn args_are_integral_and_negative_safe() {
        let rect = SnipRect::new(-1200.5, 10.5, 100.2, 50.7);
        let args = region_args(&rect, std::path::Path::new("/tmp/yilan.png"));
        let expected = ["-x", "-R", "-1201,10,101,52", "-t", "png", "/tmp/yilan.png"];
        assert_eq!(args, expected);
    }

    #[test]
    fn args_round_to_whole_points() {
        let args = region_args(
            &SnipRect::new(10.5, 10.5, 99.7, 99.7),
            std::path::Path::new("/tmp/a b.png"),
        );
        assert_eq!(args[2], "10,10,101,101");
        assert_eq!(args[5], "/tmp/a b.png");
    }

    #[test]
    fn clip_clamps_to_display_and_keeps_min_size() {
        let display = retina();
        assert_eq!(
            clip_rect(&SnipRect::new(-50.0, -50.0, 100.0, 100.0), &display),
            Ok(SnipRect::new(0.0, 0.0, 50.0, 50.0))
        );
        assert_eq!(
            clip_rect(&SnipRect::new(3000.0, 3000.0, 10.0, 10.0), &display),
            Err(CaptureError::DisplayUnavailable(1))
        );
    }

    #[test]
    fn permission_denied_maps_from_stderr() {
        let declined = "The user has declined to allow screen capture.";
        assert_eq!(map_failure(declined), CaptureError::PermissionDenied);
        let required = "screencapture: screen recording permission is required";
        assert_eq!(map_failure(required), CaptureError::PermissionDenied);
    }

    #[test]
    fn off_screen_rect_maps_to_friendly_failure() {
        let error =
            map_failure("rect (-100.0, -100.0, 100.0, 100.0) does not intersect any displays");
        assert_eq!(error.code(), "failed");
        assert!(error.to_string().contains("选区"));
    }

    #[test]
    fn empty_and_unknown_stderr_stay_failed() {
        assert!(matches!(map_failure("   "), CaptureError::Failed(_)));
        let error = map_failure("wrote file\nsomething exploded\n");
        assert_eq!(
            error,
            CaptureError::Failed("something exploded".to_string())
        );
        assert_eq!(error.code(), "failed");
    }

    #[test]
    fn error_codes_are_stable() {
        assert_eq!(CaptureError::PermissionDenied.code(), "permission_denied");
        assert_eq!(CaptureError::NoDisplays.code(), "no_displays");
        assert_eq!(
            CaptureError::DisplayUnavailable(7).code(),
            "display_unavailable"
        );
    }

    #[test]
    fn unknown_display_is_reported_without_panic() {
        let error = capture_region(u32::MAX, &SnipRect::new(0.0, 0.0, 10.0, 10.0));
        #[cfg(target_os = "macos")]
        assert!(matches!(
            error,
            Err(CaptureError::DisplayUnavailable(_)) | Err(CaptureError::NoDisplays)
        ));
        // 非 macOS 的抓屏实现返回「当前平台暂不支持截图」，不 panic。
        #[cfg(not(target_os = "macos"))]
        assert_eq!(error.unwrap_err().code(), "failed");
    }
}
