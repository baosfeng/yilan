//! 滚动截图编排：逐段抓取 + 发滚轮 + 交给 core 拼接 + 走既有出口。
//!
//! 抓取期间覆盖层只做两件事：内容全部清空（透明窗口不改变合成像素）与鼠标穿透
//! （滚轮必须打到下面的真实窗口）。窗口本身保留，Esc 才能继续响应。
//!
//! 停止条件与文案严格分开（验收口径）：页面没有滚动 / 检测到跳变，已截断 /
//! 连续 3 帧无变化，已停止 / 滚过头（重叠不足），已截断 / 已达段数上限。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::AppHandle;
use yilan_core::snip::geometry::{Point, Rect};
use yilan_core::snip::scroll::{Frame, StitchOutcome, Stitcher, MAX_SEGMENTS};
use yilan_platform::clipboard::ClipboardPort;
use yilan_platform::snip::{capture_region, scroll_at, DisplayInfo, SnipRect};

use super::export;

/// 每段滚动 = 选区高度的 80%（留 20% 重叠给行指纹匹配）。
pub const SCROLL_STEP_RATIO: f64 = 0.8;
/// 发出滚轮后等页面重绘的时间（毫秒）。
pub const SCROLL_SETTLE_MS: u64 = 320;
/// 首帧之前等覆盖层透明化的时间（毫秒）。
pub const OVERLAY_CLEAR_MS: u64 = 160;
/// 连续多少帧无变化就停（底部到底 / 懒加载停止）。
pub const NO_CHANGE_LIMIT: usize = 3;

/// 停止原因码（前端按码分支，文案不参与判断）。
pub const REASON_NO_SCROLL: &str = "no_scroll";
pub const REASON_NO_CHANGE: &str = "no_change";
pub const REASON_JUMP: &str = "jump";
pub const REASON_TOO_SMALL: &str = "too_small";
pub const REASON_FULL: &str = "full";
pub const REASON_CANCELLED: &str = "cancelled";

/// Esc 停止标志：覆盖层键位调 `request_stop`，抓取循环每轮查一次。
static STOP: AtomicBool = AtomicBool::new(false);

/// 请求停止本轮滚动截图（保留已抓到的段，照常落盘）。
pub fn request_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// 新一轮开始前清掉上一轮的停止标志。
pub fn reset_stop() {
    STOP.store(false, Ordering::SeqCst);
}

/// 本轮是否已被请求停止（不消费标志，便于多次检查）。
pub fn stop_requested() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// 一次滚动截图的结果。
#[derive(Clone, Debug)]
pub struct ScrollOutcome {
    pub segments: usize,
    pub pixel_w: u32,
    pub pixel_h: u32,
    /// 输出高度（点，= 像素 ÷ 缩放比），覆盖层卡片显示用。
    pub height_pt: f64,
    pub path: PathBuf,
    pub bytes: usize,
    pub reason: &'static str,
    pub message: String,
    /// 逐段排障日志（滚轮目标 / 重叠行数 / 停止原因）。
    pub log: Vec<String>,
}

/// 覆盖层鼠标穿透的 RAII 开关：无论走哪条出口都要恢复。
#[cfg(target_os = "macos")]
struct ClickThrough<'a> {
    app: &'a AppHandle,
}

#[cfg(target_os = "macos")]
impl Drop for ClickThrough<'_> {
    fn drop(&mut self) {
        super::overlay::set_click_through(self.app, false);
    }
}

/// 执行一次滚动截图。
///
/// `rect` 是**全局 CG 点矩形**（左上原点），调用方负责把显示本地点加上屏幕原点。
pub fn capture(
    app: Option<&AppHandle>,
    display: &DisplayInfo,
    rect: SnipRect,
    port: &dyn ClipboardPort,
) -> Result<ScrollOutcome, String> {
    let scale = display.scale();
    if rect.w < 8.0 || rect.h < 8.0 {
        return Err("滚动截图的选区太小".to_string());
    }
    reset_stop();
    let mut log: Vec<String> = Vec::new();
    log.push(format!(
        "滚动目标：{} · 选区 {}x{}pt · 段距 {:.0}pt",
        window_under(rect).unwrap_or_else(|| "（未命中窗口，按光标位置投递）".to_string()),
        rect.w,
        rect.h,
        rect.h * SCROLL_STEP_RATIO
    ));
    let target = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let step_points = rect.h * SCROLL_STEP_RATIO;
    let step_pixels = (step_points * scale).round().max(1.0) as usize;

    #[cfg(target_os = "macos")]
    let _click_through = match app {
        Some(app) => {
            super::overlay::set_click_through(app, true);
            std::thread::sleep(Duration::from_millis(OVERLAY_CLEAR_MS));
            Some(ClickThrough { app })
        }
        None => None,
    };

    let first = capture_frame(display, &rect)?;
    dump_frame(&first, 0);
    let mut stitcher = Stitcher::new(first);
    let mut inverted = false;
    let mut direction_tried = false;
    let mut streak = 0_usize;
    // 循环用 break 带回 (原因, 文案)：每条出口都自带明确文案，不共用「失败」。
    let (reason, message) = loop {
        if stop_requested() {
            let message = format!("已按 Esc 停止，保留前 {} 段", stitcher.segments());
            log.push(message.clone());
            break (REASON_CANCELLED, message);
        }
        if stitcher.segments() >= MAX_SEGMENTS {
            let message = format!("已达段数上限（{MAX_SEGMENTS} 段），已停止");
            log.push(message.clone());
            break (REASON_FULL, message);
        }
        if let Err(error) = scroll_at(target, step_points * if inverted { -1.0 } else { 1.0 }) {
            // 发不出滚轮就没有后续分段：直接收尾。
            let message = error.message();
            log.push(message.clone());
            break (REASON_NO_SCROLL, message);
        }
        std::thread::sleep(Duration::from_millis(SCROLL_SETTLE_MS));
        let next = match capture_frame(display, &rect) {
            Ok(frame) => {
                dump_frame(&frame, stitcher.segments());
                frame
            }
            Err(error) => {
                log.push(error.clone());
                break (REASON_NO_SCROLL, error);
            }
        };
        match stitcher.push(&next, step_pixels) {
            StitchOutcome::Appended { delta, overlap } => {
                streak = 0;
                log.push(format!(
                    "第 {} 段：滚动 {delta}px，重叠 {overlap} 行，累计高 {}px",
                    stitcher.segments(),
                    stitcher.height()
                ));
            }
            StitchOutcome::NoChange => {
                if !direction_tried && stitcher.segments() == 1 {
                    // 首段没动：可能是「自然滚动」方向反了，先翻转重试一次。
                    direction_tried = true;
                    inverted = true;
                    log.push("首段无变化，翻转滚动方向重试".to_string());
                    continue;
                }
                streak += 1;
                if streak >= NO_CHANGE_LIMIT {
                    let message = if stitcher.segments() == 1 {
                        "页面没有滚动（这块区域不能滚，已输出首屏）".to_string()
                    } else {
                        format!("连续 {NO_CHANGE_LIMIT} 帧无变化，已停止")
                    };
                    log.push(message.clone());
                    let reason = if stitcher.segments() == 1 {
                        REASON_NO_SCROLL
                    } else {
                        REASON_NO_CHANGE
                    };
                    break (reason, message);
                }
            }
            StitchOutcome::Jump => {
                let message = "检测到跳变，已截断".to_string();
                log.push(format!("{message}（保留前 {} 段）", stitcher.segments()));
                break (REASON_JUMP, message);
            }
            StitchOutcome::TooSmall => {
                let message = "滚过头、重叠不足，已截断".to_string();
                log.push(format!("{message}（保留前 {} 段）", stitcher.segments()));
                break (REASON_TOO_SMALL, message);
            }
            StitchOutcome::Full => {
                let message = "已达段数或高度上限，已停止".to_string();
                log.push(message.clone());
                break (REASON_FULL, message);
            }
        }
    };

    let segments = stitcher.segments();
    let frame = stitcher.into_frame();
    let bitmap =
        yilan_platform::snip::compose::Bitmap::from_rgba(frame.rgba, frame.width, frame.height)
            .map_err(|error| error.message())?;
    let png = bitmap.to_png().map_err(|error| error.message())?;
    let directory = export::quick_save_dir().ok_or_else(|| "找不到用户图片目录".to_string())?;
    let exported = export::publish_with_settings(
        &png,
        scale,
        &directory,
        export::now_ms(),
        port,
        Rect::new(rect.x, rect.y, rect.w, rect.h),
        display.id,
        "scroll",
    )?;
    Ok(ScrollOutcome {
        segments,
        pixel_w: exported.pixel_w,
        pixel_h: exported.pixel_h,
        height_pt: exported.pixel_h as f64 / if scale > 0.0 { scale } else { 1.0 },
        path: exported.path,
        bytes: exported.bytes,
        reason,
        message,
        log,
    })
}

/// 自检逃生口：`YILAN_SCROLL_SELFTEST="[delayMs,]x,y,w,h"` 直接跑一次滚动截图，
/// 不经过覆盖层点击，用于真机验收拼接质量。
///
/// 叠加 `YILAN_SCROLL_SELFTEST_DUMP=<dir>` 会把每一段原图也落盘，
/// 便于和「人工逐段截图」做独立比对。
pub fn selftest(spec: &str, port: &dyn ClipboardPort) {
    let values: Vec<f64> = spec
        .split(|character: char| character == ',' || character == ';' || character.is_whitespace())
        .filter_map(|value| value.trim().parse::<f64>().ok())
        .collect();
    let (delay_ms, numbers) = if values.len() == 5 {
        (values[0].max(0.0) as u64, &values[1..])
    } else if values.len() == 4 {
        (1_500, &values[..])
    } else {
        eprintln!("yilan: 滚动自检参数应为 [delayMs,]x,y,w,h");
        return;
    };
    let displays = yilan_platform::snip::list_displays();
    let Some(display) = displays.first().copied() else {
        eprintln!("yilan: 滚动自检没有可用屏幕");
        return;
    };
    std::thread::sleep(Duration::from_millis(delay_ms));
    let rect = SnipRect::new(
        display.frame.x + numbers[0],
        display.frame.y + numbers[1],
        numbers[2],
        numbers[3],
    );
    match capture(None, &display, rect, port) {
        Ok(outcome) => {
            eprintln!(
                "yilan: 滚动自检完成 段数 {} 尺寸 {}x{} 高度 {:.0}pt 原因 {} 文案 {} 路径 {}",
                outcome.segments,
                outcome.pixel_w,
                outcome.pixel_h,
                outcome.height_pt,
                outcome.reason,
                outcome.message,
                outcome.path.display()
            );
            for line in &outcome.log {
                eprintln!("yilan: 滚动自检日志 {line}");
            }
        }
        Err(error) => eprintln!("yilan: 滚动自检失败：{error}"),
    }
}

/// 自检落段：只有设了 `YILAN_SCROLL_SELFTEST_DUMP` 才写盘，正常运行零开销。
fn dump_frame(frame: &Frame, index: usize) {
    let Some(directory) = std::env::var_os("YILAN_SCROLL_SELFTEST_DUMP") else {
        return;
    };
    let directory = PathBuf::from(directory);
    if std::fs::create_dir_all(&directory).is_err() {
        return;
    }
    let Ok(bitmap) = yilan_platform::snip::compose::Bitmap::from_rgba(
        frame.rgba.clone(),
        frame.width,
        frame.height,
    ) else {
        return;
    };
    if let Ok(png) = bitmap.to_png() {
        let path = directory.join(format!("segment-{index:02}.png"));
        let _ = std::fs::write(&path, png);
    }
}

/// 抓一帧并转成 core 的 `Frame`。
fn capture_frame(display: &DisplayInfo, rect: &SnipRect) -> Result<Frame, String> {
    let image = capture_region(display.id, rect).map_err(|error| error.to_string())?;
    Frame::new(image.pixel_w, image.pixel_h, image.rgba)
        .ok_or_else(|| "抓到的帧尺寸与像素字节数不匹配".to_string())
}

/// 选区中心命中的顶层窗口（owner / title），只用于排障日志。
fn window_under(rect: SnipRect) -> Option<String> {
    let center = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    yilan_platform::snip::list_windows()
        .into_iter()
        .find(|window| {
            window.layer == 0
                && center.x >= window.frame.x
                && center.x <= window.frame.x + window.frame.w
                && center.y >= window.frame.y
                && center.y <= window.frame.y + window.frame.h
        })
        .map(|window| {
            let name = if window.owner.is_empty() {
                "（未知 App）".to_string()
            } else {
                window.owner.clone()
            };
            if window.title.is_empty() {
                name
            } else {
                format!("{name} · {}", window.title)
            }
        })
}
