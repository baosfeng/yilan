//! 进程级网络流量。
//!
//! macOS：`nettop -P -x -n -L 1 -J bytes_in,bytes_out` 普通用户可跑，输出 CSV。
//! 数值是**进程累计**字节，必须两帧差分后才是本期流量；第一帧只当基线用。
//! Linux / Windows：没有免特权的稳定接口（netlink sock_diag / ETW），返回 None，
//! 上层把 Top 列表留空并显示「—」，不伪造数据、不 panic。

use yilan_core::network::ProcessCounters;

#[cfg(target_os = "macos")]
mod macos {
    use super::ProcessCounters;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// 单次 nettop 调用上限；超时按「拿不到」处理，不阻塞探针线程。
    const TIMEOUT: Duration = Duration::from_secs(5);

    pub fn sample() -> Option<Vec<ProcessCounters>> {
        let text = run_with_timeout(
            "nettop",
            &["-P", "-x", "-n", "-L", "1", "-J", "bytes_in,bytes_out"],
            TIMEOUT,
        )?;
        let frames = super::parse_nettop_csv(&text);
        (!frames.is_empty()).then_some(frames)
    }

    fn run_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
        let mut child = Command::new(program)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(40)),
                Err(_) => {
                    let _ = child.kill();
                    return None;
                }
            }
        }
        let mut text = String::new();
        child.stdout.take()?.read_to_string(&mut text).ok()?;
        Some(text)
    }
}

#[cfg(target_os = "macos")]
pub use macos::sample;

#[cfg(not(target_os = "macos"))]
pub fn sample() -> Option<Vec<ProcessCounters>> {
    None
}

/// 解析 nettop 的 CSV：`name.pid,bytes_in,bytes_out,`，首行是表头。
///
/// 进程名可能含空格或点，所以按「右侧取两列数字 + 最右一个点切 pid」解析。
pub fn parse_nettop_csv(text: &str) -> Vec<ProcessCounters> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_end_matches(',');
        if line.is_empty() {
            continue;
        }
        let mut parts = line.rsplitn(3, ',');
        let Some(tx) = parts.next().and_then(|v| v.trim().parse::<u64>().ok()) else {
            continue;
        };
        let Some(rx) = parts.next().and_then(|v| v.trim().parse::<u64>().ok()) else {
            continue;
        };
        let Some(label) = parts.next() else {
            continue;
        };
        let Some((name, pid)) = label.rsplit_once('.') else {
            continue;
        };
        let Ok(pid) = pid.trim().parse::<u32>() else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        rows.push(ProcessCounters {
            pid,
            name: name.to_string(),
            rx,
            tx,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = ",bytes_in,bytes_out,\nsyslogd.613,0,381,\nmDNSResponder.743,75045982,64162749,\nGoogle Chrome H.1259,22760,24977,\ncom.apple.WebKit.WebContent.4321,1024,2048,\n";

    #[test]
    fn parses_nettop_rows() {
        let rows = parse_nettop_csv(SAMPLE);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1].name, "mDNSResponder");
        assert_eq!(rows[1].pid, 743);
        assert_eq!((rows[1].rx, rows[1].tx), (75_045_982, 64_162_749));
        // 名字里有空格
        assert_eq!(rows[2].name, "Google Chrome H");
        // 名字里有多个点，只按最后一个点切 pid
        assert_eq!(rows[3].name, "com.apple.WebKit.WebContent");
        assert_eq!(rows[3].pid, 4321);
    }

    #[test]
    fn skips_header_and_garbage() {
        assert!(parse_nettop_csv(",bytes_in,bytes_out,").is_empty());
        assert!(parse_nettop_csv("garbage\n\n123").is_empty());
        assert!(parse_nettop_csv("name.abc,1,2").is_empty());
    }

    #[test]
    fn unavailable_source_degrades_without_panic() {
        // 非 macOS 平台恒为 None；这里只断言「调用不 panic」。
        let _ = sample();
    }

    /// 真实 nettop 取证：`cargo test -p yilan-platform --lib process_net::tests::live_nettop_sample_parses -- --ignored --nocapture`。
    /// 只打印行数 / 非零行数，不打印进程名与具体进程流量。
    #[test]
    #[ignore = "真实 nettop 探针：需要本机权限（手动 --ignored 运行取证）"]
    fn live_nettop_sample_parses() {
        let rows = sample().expect("本机 nettop 应可采样");
        assert!(!rows.is_empty(), "nettop 应返回至少一行");
        println!("LIVE_NETTOP_ROWS={}", rows.len());
        let nonzero = rows.iter().filter(|row| row.rx > 0 || row.tx > 0).count();
        println!("LIVE_NETTOP_NONZERO={nonzero}");
    }
}
