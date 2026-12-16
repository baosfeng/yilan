//! macOS 剪贴板实现：NSPasteboard + 隐藏标记 + CGEvent 合成粘贴。

use std::ffi::c_void;
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::AnyThread;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSAttributedStringAppKitDocumentFormats, NSPasteboard,
    NSPasteboardItem, NSPasteboardWriting, NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSArray, NSAttributedString, NSData, NSString, NSURL};

use super::{
    ignore_reason, ClipboardContent, ClipboardPort, ClipboardRead, SourceApp, IMAGE_UTIS,
    INTERNAL_MARKER,
};

/// 纯文本 UTI。
const PLAIN_TEXT: &str = "public.utf8-plain-text";
const RTF: &str = "public.rtf";
const HTML: &str = "public.html";
const FILE_URL: &str = "public.file-url";

/// 虚拟键码 V。
const KEY_CODE_V: u16 = 9;
/// kCGEventFlagMaskCommand
const FLAG_COMMAND: u64 = 0x0010_0000;
/// kCGHIDEventTap
const HID_EVENT_TAP: u32 = 0;
/// kCGEventSourceStateCombinedSessionState
const COMBINED_SESSION_STATE: i32 = 0;
/// kCGEventNull
const EVENT_NULL: u32 = 0;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *const c_void;
    fn CGEventSetFlags(event: *const c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *const c_void);
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(value: *const c_void);
}

pub struct MacClipboard;

impl MacClipboard {
    fn pasteboard() -> Retained<NSPasteboard> {
        NSPasteboard::generalPasteboard()
    }

    fn type_names(pasteboard: &NSPasteboard) -> Vec<String> {
        pasteboard
            .types()
            .map(|types| {
                types
                    .to_vec()
                    .iter()
                    .map(|value| value.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn items(pasteboard: &NSPasteboard) -> Vec<Retained<NSPasteboardItem>> {
        pasteboard
            .pasteboardItems()
            .map(|items| items.to_vec())
            .unwrap_or_default()
    }

    fn item_string(item: &NSPasteboardItem, uti: &str) -> Option<String> {
        item.stringForType(&NSString::from_str(uti))
            .map(|value| value.to_string())
    }

    /// 原始字节（RTF / HTML 都是按 Data 存的，不能当字符串读）。
    fn item_bytes(item: &NSPasteboardItem, uti: &str) -> Option<Vec<u8>> {
        item.dataForType(&NSString::from_str(uti))
            .map(|data| data.to_vec())
            .filter(|bytes| !bytes.is_empty())
    }

    fn rtf_plain_text(item: &NSPasteboardItem) -> Option<String> {
        let data = item.dataForType(&NSString::from_str(RTF))?;
        let attributed = unsafe {
            NSAttributedString::initWithRTF_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        }?;
        Some(attributed.string().to_string())
    }

    fn file_path(item: &NSPasteboardItem) -> Option<PathBuf> {
        let raw = Self::item_string(item, FILE_URL)?;
        let url = NSURL::URLWithString(&NSString::from_str(&raw))?;
        url.path().map(|path| PathBuf::from(path.to_string()))
    }

    fn mark_internal(pasteboard: &NSPasteboard) {
        let _ = pasteboard.setString_forType(
            &NSString::from_str("1"),
            &NSString::from_str(INTERNAL_MARKER),
        );
    }

    fn write_common(pasteboard: &NSPasteboard, mark: impl FnOnce() -> bool) -> Result<(), String> {
        pasteboard.clearContents();
        if mark() {
            Self::mark_internal(pasteboard);
            Ok(())
        } else {
            Err("写入剪贴板失败".to_string())
        }
    }
}

impl ClipboardPort for MacClipboard {
    fn change_count(&self) -> Option<i64> {
        Some(Self::pasteboard().changeCount() as i64)
    }

    fn read(&self, ignored_bundle_ids: &[String]) -> Result<ClipboardRead, String> {
        let pasteboard = Self::pasteboard();
        let types = Self::type_names(&pasteboard);
        let source = self.frontmost();
        if let Some(reason) = ignore_reason(
            &types,
            source.as_ref().and_then(|item| item.bundle_id.as_deref()),
            ignored_bundle_ids,
        ) {
            eprintln!("yilan: clipboard 忽略采集（{}）", reason.as_str());
            return Ok(ClipboardRead {
                content: None,
                hidden: true,
                source,
            });
        }

        let items = Self::items(&pasteboard);

        // 文件优先：多个 fileURL 合并成一条。
        let files: Vec<PathBuf> = items
            .iter()
            .filter_map(|item| Self::file_path(item))
            .collect();
        if !files.is_empty() {
            return Ok(ClipboardRead {
                content: Some(ClipboardContent::Files(files)),
                hidden: false,
                source,
            });
        }

        // 图片：按候选 UTI 顺序取第一个可读表示。
        for uti in IMAGE_UTIS {
            let data = pasteboard
                .dataForType(&NSString::from_str(uti))
                .map(|data| data.to_vec())
                .filter(|bytes| !bytes.is_empty());
            if let Some(bytes) = data {
                return Ok(ClipboardRead {
                    content: Some(ClipboardContent::Image {
                        bytes,
                        uti: (*uti).to_string(),
                    }),
                    hidden: false,
                    source,
                });
            }
        }

        // 文本：RTF 取纯文本正文，其余取 plain text；多 item 换行合并。
        let mut segments: Vec<String> = Vec::new();
        for item in &items {
            let text = Self::rtf_plain_text(item).or_else(|| Self::item_string(item, PLAIN_TEXT));
            if let Some(text) = text {
                if !text.is_empty() {
                    segments.push(text);
                }
            }
        }
        if segments.is_empty() {
            return Ok(ClipboardRead {
                content: None,
                hidden: false,
                source,
            });
        }
        // 富格式只在单 item 时采集：多段复选各自格式归属不清，宁可只留纯文本。
        let (rtf, html) = match items.as_slice() {
            [item] => (Self::item_bytes(item, RTF), Self::item_bytes(item, HTML)),
            _ => (None, None),
        };
        Ok(ClipboardRead {
            content: Some(ClipboardContent::Text {
                text: segments.join("\n"),
                rtf,
                html,
            }),
            hidden: false,
            source,
        })
    }

    fn write_text(&self, text: &str) -> Result<(), String> {
        let pasteboard = Self::pasteboard();
        Self::write_common(&pasteboard, || {
            pasteboard.setString_forType(&NSString::from_str(text), &NSString::from_str(PLAIN_TEXT))
        })
    }

    /// 富文本写回：RTF / HTML / 纯文本三类写进同一个 pasteboard item。
    ///
    /// 目标 App 按自己最认的格式取（TextEdit 取 RTF、浏览器取 HTML、输入框取纯文本），
    /// 所以三类都要写：只写一类会让不认该格式的 App 贴不进。
    fn write_rich(&self, text: &str, rtf: Option<&str>, html: Option<&str>) -> Result<(), String> {
        let pasteboard = Self::pasteboard();
        pasteboard.clearContents();
        let mut written = false;
        if let Some(value) = rtf.filter(|value| !value.is_empty()) {
            let data = NSData::with_bytes(value.as_bytes());
            written |= pasteboard.setData_forType(Some(&data), &NSString::from_str(RTF));
        }
        if let Some(value) = html.filter(|value| !value.is_empty()) {
            let data = NSData::with_bytes(value.as_bytes());
            written |= pasteboard.setData_forType(Some(&data), &NSString::from_str(HTML));
        }
        written |= pasteboard
            .setString_forType(&NSString::from_str(text), &NSString::from_str(PLAIN_TEXT));
        if !written {
            return Err("写入剪贴板失败".to_string());
        }
        Self::mark_internal(&pasteboard);
        Ok(())
    }

    fn write_image(&self, bytes: &[u8], uti: &str) -> Result<(), String> {
        let pasteboard = Self::pasteboard();
        let data = NSData::with_bytes(bytes);
        Self::write_common(&pasteboard, || {
            pasteboard.setData_forType(Some(&data), &NSString::from_str(uti))
        })
    }

    fn write_files(&self, paths: &[PathBuf]) -> Result<(), String> {
        if paths.is_empty() {
            return Err("没有可写入的文件".to_string());
        }
        let pasteboard = Self::pasteboard();
        pasteboard.clearContents();
        let urls: Vec<Retained<NSURL>> = paths
            .iter()
            .map(|path| NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy())))
            .collect();
        let objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = urls
            .into_iter()
            .map(ProtocolObject::from_retained)
            .collect();
        let array = NSArray::from_retained_slice(&objects);
        if pasteboard.writeObjects(&array) {
            Self::mark_internal(&pasteboard);
            Ok(())
        } else {
            Err("写入文件剪贴板失败".to_string())
        }
    }

    fn accessibility_trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    fn synthesize_paste(&self) -> bool {
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), KEY_CODE_V, true);
            if down.is_null() {
                return false;
            }
            CGEventSetFlags(down, FLAG_COMMAND);
            CGEventPost(HID_EVENT_TAP, down);
            CFRelease(down);

            let up = CGEventCreateKeyboardEvent(std::ptr::null(), KEY_CODE_V, false);
            if up.is_null() {
                return false;
            }
            CGEventSetFlags(up, FLAG_COMMAND);
            CGEventPost(HID_EVENT_TAP, up);
            CFRelease(up);
        }
        true
    }

    fn frontmost(&self) -> Option<SourceApp> {
        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace.frontmostApplication()?;
        Some(SourceApp {
            bundle_id: app.bundleIdentifier().map(|value| value.to_string()),
            name: app.localizedName().map(|value| value.to_string()),
        })
    }

    fn activate(&self, bundle_id: &str) -> bool {
        let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(
            &NSString::from_str(bundle_id),
        );
        apps.to_vec()
            .first()
            .map(|app| app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows))
            .unwrap_or(false)
    }

    fn idle_seconds(&self) -> Option<f64> {
        let seconds =
            unsafe { CGEventSourceSecondsSinceLastEventType(COMBINED_SESSION_STATE, EVENT_NULL) };
        seconds.is_finite().then_some(seconds.max(0.0))
    }
}
