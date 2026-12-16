//! 进程级补充读数：线程数、打开文件数、完整命令行。
//!
//! sysinfo 在 macOS 不给线程数，这里走 libproc：
//! - `proc_pidinfo(PROC_PIDLISTTHREADS)` → 线程数；
//! - `proc_pidinfo(PROC_PIDLISTFDS)` → 打开的 fd 数；
//! - `sysctl(KERN_PROCARGS2)` → 完整命令行（无权限时 None）。
//!
//! 非 macOS 一律 None（上层显示「—」）。

/// 线程数；拿不到（无权限 / 进程已退出）返回 None。
#[cfg(target_os = "macos")]
pub fn thread_count(pid: u32) -> Option<u32> {
    macos::thread_count(pid)
}

#[cfg(not(target_os = "macos"))]
pub fn thread_count(_pid: u32) -> Option<u32> {
    None
}

/// 打开的 fd 数；拿不到返回 None。
#[cfg(target_os = "macos")]
pub fn open_files(pid: u32) -> Option<u32> {
    macos::open_files(pid)
}

#[cfg(not(target_os = "macos"))]
pub fn open_files(_pid: u32) -> Option<u32> {
    None
}

/// 完整命令行；无权限或解析失败返回 None。
#[cfg(target_os = "macos")]
pub fn command_line(pid: u32) -> Option<String> {
    macos::command_line(pid)
}

#[cfg(not(target_os = "macos"))]
pub fn command_line(_pid: u32) -> Option<String> {
    None
}

/// `KERN_PROCARGS2` 返回体解析：argv 用空格拼成一行。
///
/// 布局：`i32 argc` + `exec_path\0` + 若干 `\0` 填充 + `argc` 个 `argv\0`。
#[cfg(target_os = "macos")]
pub fn parse_cmdline(buffer: &[u8]) -> Option<String> {
    if buffer.len() < 4 {
        return None;
    }
    let argc = i32::from_ne_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]);
    if !(1..=4_096).contains(&argc) {
        return None;
    }
    let mut cursor = 4usize;
    // 跳过 exec path
    cursor += buffer[cursor..].iter().position(|byte| *byte == 0)? + 1;
    // 跳过 NUL 填充
    while cursor < buffer.len() && buffer[cursor] == 0 {
        cursor += 1;
    }
    let mut args = Vec::new();
    for _ in 0..argc {
        if cursor >= buffer.len() {
            break;
        }
        let end = match buffer[cursor..].iter().position(|byte| *byte == 0) {
            Some(end) => cursor + end,
            None => buffer.len(),
        };
        args.push(String::from_utf8_lossy(&buffer[cursor..end]).into_owned());
        cursor = end + 1;
    }
    (!args.is_empty()).then(|| args.join(" "))
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_int, c_void};

    /// `sys/proc_info.h`：列举线程 / 列举 fd。
    const PROC_PIDLISTFDS: c_int = 1;
    const PROC_PIDLISTTHREADS: c_int = 6;
    /// 单次探测的缓冲（线程 4096 个 / fd 4096 个足够覆盖绝大多数进程）。
    const LIST_BYTES: usize = 4_096 * 8;
    /// `sys/sysctl.h`：KERN_PROCARGS2。
    const KERN_PROCARGS2: c_int = 49;
    const ARG_MAX_BYTES: usize = 256 * 1024;

    #[link(name = "proc")]
    extern "C" {
        fn proc_pidinfo(
            pid: c_int,
            flavor: c_int,
            arg: u64,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
    }

    pub fn thread_count(pid: u32) -> Option<u32> {
        // 每个线程一个 u64 id。
        let count = list_count(pid, PROC_PIDLISTTHREADS, 8)?;
        (count > 0).then_some(count)
    }

    pub fn open_files(pid: u32) -> Option<u32> {
        // 每个 fd 一个 8 字节的 proc_fdinfo。
        list_count(pid, PROC_PIDLISTFDS, 8)
    }

    fn list_count(pid: u32, flavor: c_int, entry_bytes: usize) -> Option<u32> {
        let mut buffer = vec![0u8; LIST_BYTES];
        let bytes = unsafe {
            proc_pidinfo(
                pid as c_int,
                flavor,
                0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as c_int,
            )
        };
        if bytes <= 0 {
            return None;
        }
        Some((bytes as usize / entry_bytes) as u32)
    }

    pub fn command_line(pid: u32) -> Option<String> {
        let mut mib: [c_int; 3] = [libc::CTL_KERN, KERN_PROCARGS2, pid as c_int];
        let mut buffer = vec![0u8; ARG_MAX_BYTES];
        let mut size = buffer.len();
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                buffer.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || size < 4 {
            return None;
        }
        super::parse_cmdline(&buffer[..size])
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn build(argc: i32, exec: &str, args: &[&str]) -> Vec<u8> {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&argc.to_ne_bytes());
        buffer.extend_from_slice(exec.as_bytes());
        buffer.push(0);
        buffer.extend_from_slice(&[0, 0, 0]);
        for arg in args {
            buffer.extend_from_slice(arg.as_bytes());
            buffer.push(0);
        }
        buffer
    }

    #[test]
    fn cmdline_joins_argv() {
        let buffer = build(3, "/bin/zsh", &["zsh", "-lc", "ls -la"]);
        assert_eq!(parse_cmdline(&buffer).as_deref(), Some("zsh -lc ls -la"));
    }

    #[test]
    fn cmdline_rejects_garbage() {
        assert_eq!(parse_cmdline(&[]), None);
        assert_eq!(parse_cmdline(&[0, 0, 0, 0]), None, "argc 0 非法");
        assert_eq!(parse_cmdline(&[0xff, 0xff, 0xff, 0x7f]), None, "argc 越界");
    }

    /// 真机自检：本进程的线程数 / fd 数必须是正数。
    #[test]
    fn own_process_reports_threads_and_fds() {
        let pid = std::process::id();
        let threads = thread_count(pid).expect("本进程线程数可读");
        assert!(threads >= 1);
        let files = open_files(pid).expect("本进程 fd 数可读");
        assert!(files >= 1);
    }
}
