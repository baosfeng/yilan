//! 机器指纹：凭据密钥派生的 `machine_seed`。
//!
//! macOS 用 `gethostuuid(3)`（硬件 UUID，换机即变，正是「换机后旧密文解不开」的来源）；
//! 拿不到时返回空 —— 密钥仍有 32 字节随机 `file_seed` 兜底，只是少了一层绑定。

/// 机器种子。拿不到返回空 `Vec`（调用方不得据此判定失败）。
#[cfg(target_os = "macos")]
pub fn machine_seed() -> Vec<u8> {
    let mut uuid = [0u8; 16];
    // 超时 1s：timeout 传 NULL 会无限等待，这里显式给一个期限。
    let timeout = libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    let result = unsafe { libc::gethostuuid(uuid.as_mut_ptr(), &timeout) };
    if result == 0 {
        uuid.to_vec()
    } else {
        Vec::new()
    }
}

/// Linux：尽力读 `/etc/machine-id`（读不到就是空）；其它平台降级为空。
#[cfg(not(target_os = "macos"))]
pub fn machine_seed() -> Vec<u8> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(bytes) = std::fs::read("/etc/machine-id") {
            let trimmed: Vec<u8> = bytes
                .into_iter()
                .filter(|byte| !byte.is_ascii_whitespace())
                .collect();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_seed_is_stable_and_never_panics() {
        let seed = machine_seed();
        // 沙箱 / 无主机 UUID 的机器允许为空；有值时 macOS 必须是 16 字节硬件 UUID。
        assert!(
            seed.is_empty() || seed.len() == 16 || cfg!(target_os = "linux"),
            "意外的 machine_seed 长度 {}",
            seed.len()
        );
        // 两次调用稳定
        assert_eq!(machine_seed(), seed);
    }
}
