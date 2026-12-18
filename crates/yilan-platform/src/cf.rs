//! CoreFoundation 的最小 FFI 封装（仅 macOS）。
//!
//! 只做「CF 对象 → Rust 值」的读取与生命周期管理，不含业务口径。
//! 约定：`copy_*` 返回 +1 引用，调用方负责 `release`；数组 / 字典里的值是借用，不释放。

use std::ffi::{c_char, c_void, CString};
use std::ptr;

pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFArrayRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFDataRef = *const c_void;
pub type CFIndex = isize;

/// kCFStringEncodingUTF8
const UTF8: u32 = 0x0800_0100;
const NUMBER_SINT32: i64 = 3;
const NUMBER_SINT64: i64 = 4;
const NUMBER_FLOAT64: i64 = 6;

#[repr(C)]
pub struct DictionaryCallbacks {
    _private: [u8; 0],
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFStringCreateWithCString(
        alloc: CFAllocatorRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        string: CFStringRef,
        buffer: *mut c_char,
        size: CFIndex,
        encoding: u32,
    ) -> u8;
    fn CFNumberCreate(alloc: CFAllocatorRef, kind: i64, value: *const c_void) -> CFTypeRef;
    fn CFNumberGetValue(number: CFTypeRef, kind: i64, value: *mut c_void) -> u8;
    fn CFDictionaryCreate(
        alloc: CFAllocatorRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: CFIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFDictionaryRef;
    fn CFDictionaryGetValue(dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    fn CFArrayGetCount(array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(array: CFArrayRef, index: CFIndex) -> CFTypeRef;
    fn CFBooleanGetValue(value: CFTypeRef) -> u8;
    fn CFGetTypeID(value: CFTypeRef) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFDataGetTypeID() -> usize;
    fn CFDataGetLength(data: CFDataRef) -> CFIndex;
    fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
    #[link_name = "kCFTypeDictionaryKeyCallBacks"]
    static KEY_CALLBACKS: DictionaryCallbacks;
    #[link_name = "kCFTypeDictionaryValueCallBacks"]
    static VALUE_CALLBACKS: DictionaryCallbacks;
}

/// 释放一个 +1 引用的 CF 对象；空指针忽略。
pub fn release(value: CFTypeRef) {
    if !value.is_null() {
        unsafe { CFRelease(value) };
    }
}

fn string(text: &str) -> Option<CFStringRef> {
    let c_text = CString::new(text).ok()?;
    let value = unsafe { CFStringCreateWithCString(ptr::null(), c_text.as_ptr(), UTF8) };
    (!value.is_null()).then_some(value)
}

/// Rust 字符串 → CFString（+1 引用）。
pub fn cf_string(text: &str) -> Option<CFStringRef> {
    string(text)
}

/// CFString → Rust 字符串；非字符串或转换失败返回 None。
pub fn string_value(value: CFTypeRef) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // 先验类型：对非 CFString 调 CFStringGetCString 会抛 ObjC 异常并终止进程。
    if unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() } {
        return None;
    }
    let mut buffer = [0i8; 256];
    let ok =
        unsafe { CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as CFIndex, UTF8) };
    if ok == 0 {
        return None;
    }
    let c_str = unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) };
    Some(c_str.to_string_lossy().into_owned())
}

/// CFNumber → i64（数值类型间由 CoreFoundation 负责转换）。
pub fn number_i64(value: CFTypeRef) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(value) != CFNumberGetTypeID() {
            return None;
        }
        let mut out: i64 = 0;
        if CFNumberGetValue(value, NUMBER_SINT64, (&mut out as *mut i64).cast()) == 0 {
            return None;
        }
        Some(out)
    }
}

/// CFNumber → f64。
pub fn number_f64(value: CFTypeRef) -> Option<f64> {
    if value.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(value) != CFNumberGetTypeID() {
            return None;
        }
        let mut out: f64 = 0.0;
        if CFNumberGetValue(value, NUMBER_FLOAT64, (&mut out as *mut f64).cast()) == 0 {
            return None;
        }
        Some(out)
    }
}

/// CFData → 字节拷贝；非 CFData / 空数据返回 None。
///
/// 例：IOKit 属性 `voltage-states9` 就是 CFData，每 8 字节一对 `(freq_hz, voltage_mv)`。
pub fn data_bytes(value: CFTypeRef) -> Option<Vec<u8>> {
    if value.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(value) != CFDataGetTypeID() {
            return None;
        }
        let len = CFDataGetLength(value);
        if len <= 0 {
            return None;
        }
        let ptr = CFDataGetBytePtr(value);
        if ptr.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(ptr, len as usize).to_vec())
    }
}

/// 是否为 CFDictionary（对非字典调 CFDictionaryGetValue 会崩）。
pub fn is_dictionary(value: CFTypeRef) -> bool {
    !value.is_null() && unsafe { CFGetTypeID(value) == CFDictionaryGetTypeID() }
}

/// CFBoolean → bool；非布尔返回 None。
pub fn boolean(value: CFTypeRef) -> Option<bool> {
    if value.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(value) != CFBooleanGetTypeID() {
            return None;
        }
        Some(CFBooleanGetValue(value) != 0)
    }
}

/// 字典取值（借用引用，不释放）。
pub fn dict_get(dict: CFDictionaryRef, key: &str) -> Option<CFTypeRef> {
    if dict.is_null() {
        return None;
    }
    let key = string(key)?;
    let value = unsafe { CFDictionaryGetValue(dict, key) };
    release(key);
    (!value.is_null()).then_some(value)
}

/// CFArray 的元素（借用引用，数组活着期间有效）。
pub fn array_values(array: CFArrayRef) -> Vec<CFTypeRef> {
    if array.is_null() {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(array) };
    (0..count.max(0))
        .filter_map(|index| {
            let value = unsafe { CFArrayGetValueAtIndex(array, index) };
            (!value.is_null()).then_some(value)
        })
        .collect()
}

/// CFArray 元素个数；空指针按 0。
pub fn array_len(array: CFArrayRef) -> usize {
    if array.is_null() {
        return 0;
    }
    unsafe { CFArrayGetCount(array) }.max(0) as usize
}

/// 按下标取 CFArray 元素（借用引用）。
pub fn array_at(array: CFArrayRef, index: usize) -> Option<CFTypeRef> {
    if array.is_null() || index >= array_len(array) {
        return None;
    }
    let value = unsafe { CFArrayGetValueAtIndex(array, index as CFIndex) };
    (!value.is_null()).then_some(value)
}

/// 用一串 (键, 值) 建不可变字典；键会在建好后释放（字典持有引用）。
pub fn make_dict(pairs: &[(&str, CFTypeRef)]) -> Option<CFDictionaryRef> {
    let mut keys: Vec<CFStringRef> = Vec::with_capacity(pairs.len());
    for (key, _) in pairs {
        match string(key) {
            Some(key) => keys.push(key),
            None => {
                keys.iter().for_each(|key| release(*key));
                return None;
            }
        }
    }
    let values: Vec<CFTypeRef> = pairs.iter().map(|(_, value)| *value).collect();
    let dict = unsafe {
        CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as CFIndex,
            ptr::addr_of!(KEY_CALLBACKS).cast(),
            ptr::addr_of!(VALUE_CALLBACKS).cast(),
        )
    };
    keys.iter().for_each(|key| release(*key));
    (!dict.is_null()).then_some(dict)
}

/// i32 → CFNumber（+1 引用）。
pub fn number_i32(value: i32) -> Option<CFTypeRef> {
    let number =
        unsafe { CFNumberCreate(ptr::null(), NUMBER_SINT32, (&value as *const i32).cast()) };
    (!number.is_null()).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_round_trip() {
        let value = cf_string("yilan.cf.测试").expect("建字符串");
        assert_eq!(string_value(value).as_deref(), Some("yilan.cf.测试"));
        release(value);
        // 空指针与非字符串都是 None，不 panic
        assert_eq!(string_value(ptr::null()), None);
        let number = number_i32(7).expect("建数字");
        assert_eq!(string_value(number), None);
        release(number);
    }

    #[test]
    fn dictionary_reads_numbers_and_booleans() {
        let key_ok = cf_string("ok").unwrap();
        let key_no = cf_string("no").unwrap();
        let number = number_i32(42).unwrap();
        let value = cf_string("done").unwrap();
        let dict = make_dict(&[("ok", number), ("no", value)]).expect("建字典");
        let got = dict_get(dict, "ok").expect("取到数字");
        assert_eq!(number_i64(got), Some(42));
        assert_eq!(number_f64(got), Some(42.0));
        // 字符串键取不到、非数值返回 None
        assert!(dict_get(dict, "missing").is_none());
        assert_eq!(boolean(got), None);
        release(dict);
        release(number);
        release(value);
        release(key_ok);
        release(key_no);
    }
}
