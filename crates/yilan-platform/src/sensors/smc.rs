//! SMC 风扇转速（只读）。
//!
//! 数据结构与 C 侧 `SMCKeyData_t` 逐字节一致（80 字节）；key / dataType 在 arm64 上是
//! 大端字符序（`#KEY` 的 u32 按 big-endian 读出才是 `#KEY`）。
//!
//! 键位：`FNum`（风扇数，ui8）、`F<i>Ac`（当前转速，fpe2）、`F<i>Mn` / `F<i>Mx`（量程）。
//! 部分 Apple Silicon 机型不暴露风扇键，此时 `fans()` 返回空数组（UI 显示「—」）。

use std::ffi::{c_char, c_void, CString};

use yilan_core::FanReading;

/// SMC 选择子：`KERNEL_INDEX_SMC`。
const KERNEL_INDEX_SMC: u32 = 2;
/// `SMC_CMD_READ_KEYINFO` / `SMC_CMD_READ_BYTES`。
const CMD_READ_KEYINFO: u8 = 9;
const CMD_READ_BYTES: u8 = 5;
/// 风扇数上限：只是防御异常键值（真实机型 ≤ 4）。
const MAX_FANS: u8 = 8;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Vers {
    major: u8,
    minor: u8,
    build: u8,
    reserved: u8,
    release: u16,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct PLimit {
    version: u16,
    length: u16,
    cpu_limit: u32,
    gpu_limit: u32,
    mem_limit: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct KeyInfo {
    data_size: u32,
    data_type: u32,
    data_attributes: u8,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct KeyData {
    key: u32,
    vers: Vers,
    p_limit: PLimit,
    key_info: KeyInfo,
    result: u8,
    status: u8,
    data8: u8,
    data32: u32,
    bytes: [u8; 32],
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, owning_task: u32, kind: u32, connection: *mut u32) -> i32;
    fn IOServiceClose(connection: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    /// mach_task_self() 的符号（绕开 libc 里已标记 deprecated 的函数）。
    static mach_task_self_: u32;
    fn IOConnectCallStructMethod(
        connection: u32,
        selector: u32,
        input: *const c_void,
        input_size: usize,
        output: *mut c_void,
        output_size: *mut usize,
    ) -> i32;
}

pub struct SmcProbe {
    connection: u32,
}

impl SmcProbe {
    pub fn open() -> Option<Self> {
        let name = CString::new("AppleSMC").ok()?;
        unsafe {
            let service = IOServiceGetMatchingService(0, IOServiceMatching(name.as_ptr()));
            if service == 0 {
                return None;
            }
            let mut connection: u32 = 0;
            let result = IOServiceOpen(service, mach_task_self_, 0, &mut connection);
            IOObjectRelease(service);
            if result != 0 || connection == 0 {
                return None;
            }
            Some(Self { connection })
        }
    }

    /// `FNum` 为 0 或读不到 → 空数组。
    pub fn fans(&self) -> Vec<FanReading> {
        let Some(count) = self.read_u8("FNum") else {
            return Vec::new();
        };
        (0..count.min(MAX_FANS))
            .map(|index| FanReading {
                index,
                rpm: self.read_rpm(&format!("F{index}Ac")),
                min_rpm: self.read_rpm(&format!("F{index}Mn")),
                max_rpm: self.read_rpm(&format!("F{index}Mx")),
            })
            .collect()
    }

    fn read_u8(&self, name: &str) -> Option<u8> {
        let (data_type, bytes, size) = self.read_raw(name)?;
        // ui8 / flag 等单字节量
        if size != 1 {
            return None;
        }
        let _ = data_type;
        Some(bytes[0])
    }

    /// 转速类键：fpe2（4 倍定点）为主，兼容 ui16 / flt。
    fn read_rpm(&self, name: &str) -> Option<u32> {
        let (data_type, bytes, size) = self.read_raw(name)?;
        let text = type_name(data_type);
        let value = match text.as_str() {
            "fpe2" if size >= 2 => ((bytes[0] as f32) * 256.0 + bytes[1] as f32) / 4.0,
            "ui16" if size >= 2 => (bytes[0] as f32) * 256.0 + bytes[1] as f32,
            "flt" | "flt " if size >= 4 => {
                f32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            }
            _ => return None,
        };
        if !value.is_finite() || !(0.0..=100_000.0).contains(&value) {
            return None;
        }
        Some(value.round() as u32)
    }

    /// 读取任意键：返回 (dataType, bytes, dataSize)。
    fn read_raw(&self, name: &str) -> Option<(u32, [u8; 32], u32)> {
        let key = key_code(name)?;
        let info = self.key_info(key)?;
        if info.data_size == 0 || info.data_size > 32 {
            return None;
        }
        let mut input = KeyData {
            key,
            key_info: info,
            data8: CMD_READ_BYTES,
            ..KeyData::default()
        };
        let mut output = KeyData::default();
        let mut size = std::mem::size_of::<KeyData>();
        let result = unsafe {
            IOConnectCallStructMethod(
                self.connection,
                KERNEL_INDEX_SMC,
                (&mut input as *mut KeyData).cast(),
                std::mem::size_of::<KeyData>(),
                (&mut output as *mut KeyData).cast(),
                &mut size,
            )
        };
        if result != 0 || output.result != 0 {
            return None;
        }
        Some((info.data_type, output.bytes, info.data_size))
    }

    fn key_info(&self, key: u32) -> Option<KeyInfo> {
        let mut input = KeyData {
            key,
            data8: CMD_READ_KEYINFO,
            ..KeyData::default()
        };
        let mut output = KeyData::default();
        let mut size = std::mem::size_of::<KeyData>();
        let result = unsafe {
            IOConnectCallStructMethod(
                self.connection,
                KERNEL_INDEX_SMC,
                (&mut input as *mut KeyData).cast(),
                std::mem::size_of::<KeyData>(),
                (&mut output as *mut KeyData).cast(),
                &mut size,
            )
        };
        if result != 0 || output.result != 0 || output.key_info.data_size == 0 {
            return None;
        }
        Some(output.key_info)
    }
}

impl Drop for SmcProbe {
    fn drop(&mut self) {
        unsafe { IOServiceClose(self.connection) };
    }
}

/// 4 字符键名 → u32（big-endian 字符序，与 arm64 实测一致）。
fn key_code(name: &str) -> Option<u32> {
    let bytes = name.as_bytes();
    if bytes.len() != 4 {
        return None;
    }
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// dataType（u32，big-endian 字符序）→ 4 字符类型名。
fn type_name(data_type: u32) -> String {
    String::from_utf8_lossy(&data_type.to_be_bytes())
        .trim_end()
        .to_string()
}

/// 键结构体必须是 80 字节，否则与内核约定不符（编错会读到垃圾值）。
const _: () = assert!(std::mem::size_of::<KeyData>() == 80);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_and_type_are_big_endian_chars() {
        assert_eq!(key_code("F0Ac"), Some(u32::from_be_bytes(*b"F0Ac")));
        assert_eq!(type_name(u32::from_be_bytes(*b"fpe2")), "fpe2");
        assert_eq!(key_code("F0A"), None);
        assert_eq!(key_code("F0Acd"), None);
    }

    /// 真机自检：有风扇键的机型应给出合理 rpm；没有风扇键的机型返回空数组（两者都不 panic）。
    #[test]
    fn fans_are_plausible_or_absent() {
        let Some(probe) = SmcProbe::open() else {
            return;
        };
        let fans = probe.fans();
        assert!(fans.len() <= MAX_FANS as usize);
        for fan in fans {
            if let Some(rpm) = fan.rpm {
                assert!(rpm <= 20_000, "转速越界: {rpm}");
            }
        }
    }
}
