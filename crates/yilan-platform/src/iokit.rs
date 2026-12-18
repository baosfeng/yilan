//! IOKit 服务枚举的最小封装（仅 macOS）。
//!
//! `IOServiceMatching` 返回的字典由 `IOServiceGetMatchingServices` 接管，
//! 取到的服务对象与迭代器都必须成对 `IOObjectRelease`。

use std::ffi::{c_char, c_void, CString};
use std::ptr;

use crate::cf::{self, CFAllocatorRef, CFDictionaryRef, CFStringRef, CFTypeRef};

pub type IoObject = u32;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(
        master_port: u32,
        matching: CFDictionaryRef,
        existing: *mut IoObject,
    ) -> i32;
    fn IOIteratorNext(iterator: IoObject) -> IoObject;
    fn IOObjectRelease(object: IoObject) -> i32;
    fn IORegistryEntryCreateCFProperty(
        entry: IoObject,
        key: CFStringRef,
        allocator: CFAllocatorRef,
        options: u32,
    ) -> CFTypeRef;
    fn IORegistryEntryGetRegistryEntryID(entry: IoObject, entry_id: *mut u64) -> i32;
    fn IORegistryEntryGetChildIterator(
        entry: IoObject,
        plane: *const c_char,
        iterator: *mut IoObject,
    ) -> i32;
}

/// 以服务类名枚举 IOKit 服务。
pub struct ServiceIterator {
    iterator: IoObject,
    done: bool,
}

impl ServiceIterator {
    /// `class` 例如 `IOAccelerator` / `IOBlockStorageDriver`。
    pub fn new(class: &str) -> Option<Self> {
        let class = CString::new(class).ok()?;
        let matching = unsafe { IOServiceMatching(class.as_ptr()) };
        if matching.is_null() {
            return None;
        }
        let mut iterator: IoObject = 0;
        let kr = unsafe { IOServiceGetMatchingServices(0, matching, &mut iterator) };
        if kr != 0 || iterator == 0 {
            return None;
        }
        Some(Self {
            iterator,
            done: false,
        })
    }

    /// 取下一个服务；调用方负责 `release_object`。
    pub fn next(&mut self) -> Option<IoObject> {
        if self.done {
            return None;
        }
        let service = unsafe { IOIteratorNext(self.iterator) };
        if service == 0 {
            self.done = true;
            return None;
        }
        Some(service)
    }
}

impl Drop for ServiceIterator {
    fn drop(&mut self) {
        if self.iterator != 0 {
            unsafe { IOObjectRelease(self.iterator) };
            self.iterator = 0;
        }
    }
}

/// 以 `IOService` 平面枚举子节点（例如 IOAccelerator → AGXDeviceUserClient）。
pub struct ChildIterator {
    iterator: IoObject,
    done: bool,
}

impl ChildIterator {
    pub fn new(parent: IoObject) -> Option<Self> {
        let plane = CString::new("IOService").ok()?;
        let mut iterator: IoObject = 0;
        let kr = unsafe { IORegistryEntryGetChildIterator(parent, plane.as_ptr(), &mut iterator) };
        if kr != 0 || iterator == 0 {
            return None;
        }
        Some(Self {
            iterator,
            done: false,
        })
    }

    /// 取下一个子节点；调用方负责 `release_object`。
    pub fn next(&mut self) -> Option<IoObject> {
        if self.done {
            return None;
        }
        let child = unsafe { IOIteratorNext(self.iterator) };
        if child == 0 {
            self.done = true;
            return None;
        }
        Some(child)
    }
}

impl Drop for ChildIterator {
    fn drop(&mut self) {
        if self.iterator != 0 {
            unsafe { IOObjectRelease(self.iterator) };
            self.iterator = 0;
        }
    }
}

pub fn release_object(object: IoObject) {
    if object != 0 {
        unsafe { IOObjectRelease(object) };
    }
}

/// 读属性（+1 引用，调用方释放）。属性不存在返回 None。
pub fn copy_property(entry: IoObject, key: &str) -> Option<CFTypeRef> {
    let key = cf::cf_string(key)?;
    let value = unsafe { IORegistryEntryCreateCFProperty(entry, key, ptr::null(), 0) };
    cf::release(key);
    (!value.is_null()).then_some(value)
}

/// 注册表项 ID；失败返回 None。
pub fn registry_entry_id(entry: IoObject) -> Option<u64> {
    let mut id: u64 = 0;
    let kr = unsafe { IORegistryEntryGetRegistryEntryID(entry, &mut id) };
    (kr == 0).then_some(id)
}
