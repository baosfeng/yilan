//! Gemini（Antigravity）额度解码 —— 纯函数，离线可测。
//!
//! **不走 HTTP**：OpenUsage 的 Antigravity provider 是本地运行 `agy usage --json`（Google 登录后的
//! Antigravity CLI），没有公开 HTTP 额度端点。M16.4 起 [`run_usage`] 会真正执行本机 CLI（30s 超时，
//! 候选路径与 OpenUsage `AntigravityCLI.findExecutable` 一致），[decode] 仍可离线回放。
//! 本机没有安装 / 登录 `agy`，真实 CLI 输出未验证。响应形状取自 OpenUsage
//! `Providers/Antigravity/AntigravityUsageMapper.swift` 与单测夹具。
//!
//! 字段：`command.data.groups[].buckets[] = {id, window: "5h"|"weekly", remaining_fraction, reset_time?, disabled?}`。
//! `remaining_fraction` 是**剩余**比例（0..1），直接使用（不要 1-x）；`reset_time` 为 Unix epoch 表示
//! 「未使用的窗口」→ 无重置时刻。未知 id 忽略；已知 id 的字段不合法 → invalid。

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use yilan_core::billing::{Balance, PercentLimit, QuotaWindow, WindowKind};

use crate::decode::{invalid_json, parse_rfc3339_ms, Decoded};
use crate::error::{BillingError, DecodeError, ErrorKind};

struct Metric {
    id: &'static str,
    window: &'static str,
    kind: WindowKind,
    duration_secs: i64,
    title: &'static str,
}

/// OpenUsage 的 5 个指标（顺序即展示顺序）。
const METRICS: [Metric; 5] = [
    Metric {
        id: "gemini-5h",
        window: "5h",
        kind: WindowKind::Session,
        duration_secs: 18_000,
        title: "Gemini 5 小时",
    },
    Metric {
        id: "gemini-weekly",
        window: "weekly",
        kind: WindowKind::Weekly,
        duration_secs: 604_800,
        title: "Gemini 每周",
    },
    Metric {
        id: "gemini-argon-wtu-weekly",
        window: "weekly",
        kind: WindowKind::Weekly,
        duration_secs: 604_800,
        title: "Argon 每周",
    },
    Metric {
        id: "3p-5h",
        window: "5h",
        kind: WindowKind::Session,
        duration_secs: 18_000,
        title: "其它 5 小时",
    },
    Metric {
        id: "3p-weekly",
        window: "weekly",
        kind: WindowKind::Weekly,
        duration_secs: 604_800,
        title: "其它 每周",
    },
];

/// 解析 `agy usage --json` 的输出。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| invalid_json("Gemini (Antigravity)"))?;
    let status = root.get("status").and_then(Value::as_str);
    let command = root.get("command").and_then(Value::as_object);
    let name = command
        .and_then(|command| command.get("name"))
        .and_then(Value::as_str);
    if status != Some("SUCCESS") || name != Some("usage") {
        return Err(DecodeError::invalid(
            "Antigravity CLI 输出不是成功的 usage 响应（可能未登录或接口已变更）",
        ));
    }
    let groups = command
        .and_then(|command| command.get("data"))
        .and_then(|data| data.get("groups"))
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::invalid("Antigravity CLI 输出缺少 groups"))?;

    // (指标下标, 剩余比例, 重置时刻)
    let mut reported: Vec<(usize, f64, Option<i64>)> = Vec::new();
    let mut seen = HashSet::new();
    for group in groups {
        let buckets = group
            .get("buckets")
            .and_then(Value::as_array)
            .ok_or_else(|| DecodeError::invalid("Antigravity 输出缺少 buckets"))?;
        for bucket in buckets {
            let id = bucket
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| DecodeError::invalid("Antigravity bucket 缺少 id"))?;
            let Some(index) = METRICS.iter().position(|metric| metric.id == id) else {
                continue;
            };
            if let Some(disabled) = bucket.get("disabled") {
                if !disabled.is_null() {
                    let flag = disabled.as_bool().ok_or_else(|| {
                        DecodeError::invalid("Antigravity bucket 的 disabled 不是布尔")
                    })?;
                    if flag {
                        continue;
                    }
                }
            }
            if !seen.insert(id) {
                return Err(DecodeError::invalid("Antigravity 输出了重复的额度指标"));
            }
            let window = bucket
                .get("window")
                .and_then(Value::as_str)
                .ok_or_else(|| DecodeError::invalid("Antigravity bucket 缺少 window"))?;
            if window != METRICS[index].window {
                return Err(DecodeError::invalid(
                    "Antigravity bucket 的 window 与 id 不匹配",
                ));
            }
            let remaining = bucket
                .get("remaining_fraction")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .ok_or_else(|| {
                    DecodeError::invalid("Antigravity bucket 缺少 remaining_fraction")
                })?;
            if !(0.0..=1.0).contains(&remaining) {
                return Err(DecodeError::invalid(
                    "Antigravity 的 remaining_fraction 超出 0..1",
                ));
            }
            let reset_ms = match bucket.get("reset_time") {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) => {
                    let ms = parse_rfc3339_ms(text).ok_or_else(|| {
                        DecodeError::invalid("Antigravity 的 reset_time 无法解析")
                    })?;
                    // 未使用的窗口会用 Unix epoch 表示“无重置时刻”。
                    (ms > 0).then_some(ms)
                }
                Some(_) => {
                    return Err(DecodeError::invalid("Antigravity 的 reset_time 不是字符串"))
                }
            };
            reported.push((index, remaining, reset_ms));
        }
    }
    if reported.is_empty() {
        return Err(DecodeError::invalid(
            "Antigravity CLI 输出里没有可识别的额度窗口",
        ));
    }

    let mut limits = Vec::new();
    for (index, metric) in METRICS.iter().enumerate() {
        let Some((_, remaining, reset_ms)) = reported.iter().find(|(at, ..)| *at == index) else {
            continue;
        };
        let window = reset_ms.map(|ms| QuotaWindow::new(metric.kind, metric.duration_secs, ms));
        limits.push(
            PercentLimit::new(metric.id, metric.title, Some(*remaining))
                .with_resets(*reset_ms)
                .with_window(window),
        );
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

/// `agy usage --json` 的单次超时（秒），与 OpenUsage 一致。
pub const CLI_TIMEOUT_SECS: u64 = 30;
/// 找不到 CLI 时的可操作文案。
pub const INSTALL_HINT: &str =
    "未找到 Antigravity CLI（agy）。请安装 agy 1.5.22 或更高版本并登录后重试";
/// CLI 要求登录。
pub const SIGN_IN_HINT: &str = "Antigravity CLI 未登录，请先在终端运行 agy 完成登录";
/// CLI 其它失败。
pub const CLI_FAILED: &str = "Antigravity CLI 执行失败（可能未登录或版本过旧）";

/// 与本机 HOME 拼出的候选路径（顺序同 OpenUsage `AntigravityCLI.findExecutable`；跳过 mise shim）。
pub fn candidate_paths(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".local/bin/agy"),
        PathBuf::from("/opt/homebrew/bin/agy"),
        PathBuf::from("/usr/local/bin/agy"),
        home.join(".local/share/mise/installs/antigravity-cli/global/agy"),
        home.join(".local/share/mise/installs/antigravity-cli/latest/agy"),
    ]
}

/// 查找可执行文件（用文件存在性做候选筛选；真正执行时 spawn 失败仍按「未安装」处理）。
pub fn find_executable(home: &Path) -> Option<PathBuf> {
    candidate_paths(home).into_iter().find(|path| {
        std::fs::metadata(path)
            .map(|meta| meta.is_file())
            .unwrap_or(false)
    })
}

/// 当前 HOME（读不到 → `None`，只影响 CLI 查找，不影响离线解码）。
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// 执行 `agy usage --json` 并解码 stdout。`timeout` 由调用方给（生产 30s，测试可缩短）。
pub fn run_usage(program: &Path, timeout: Duration) -> Result<Decoded, BillingError> {
    // 继承用户 HOME 以复用其 `agy` 登录态；只关闭自动更新，避免刷新时改用户的 CLI。
    let mut child = Command::new(program)
        .args(["usage", "--json"])
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| BillingError::new(ErrorKind::Invalid, INSTALL_HINT))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| BillingError::new(ErrorKind::Invalid, CLI_FAILED))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| BillingError::new(ErrorKind::Invalid, CLI_FAILED))?;
    // 先起读线程：CLI 输出超过管道缓冲时不会卡住。
    let stdout_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout.read_to_end(&mut buffer);
        buffer
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stderr.read_to_end(&mut buffer);
        buffer
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(BillingError::new(
                        ErrorKind::Transport,
                        format!("Antigravity CLI 超时（{} 秒）", timeout_label(timeout)),
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(BillingError::new(ErrorKind::Invalid, CLI_FAILED));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    if !status.success() {
        let text = String::from_utf8_lossy(&stderr);
        let message = if text.contains("Please sign in") {
            SIGN_IN_HINT
        } else {
            CLI_FAILED
        };
        return Err(BillingError::new(ErrorKind::Invalid, message));
    }
    let body =
        String::from_utf8(stdout).map_err(|_| BillingError::new(ErrorKind::Invalid, CLI_FAILED))?;
    decode(&body).map_err(BillingError::from)
}

fn timeout_label(timeout: Duration) -> String {
    if timeout.as_secs() > 0 {
        timeout.as_secs().to_string()
    } else {
        format!("{:.1}", timeout.as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(buckets: &str) -> String {
        format!(
            r#"{{"status":"SUCCESS","command":{{"name":"usage","data":{{"description":"Usage","groups":[{{"name":"g","buckets":[{buckets}]}}]}}}}}}"#
        )
    }

    /// OpenUsage 单测夹具（AntigravityUsageMapperTests）。
    const FIXTURE: &str = r#"{
      "status":"SUCCESS",
      "command":{"name":"usage","data":{"description":"Usage","groups":[
        {"name":"Claude and GPT models","buckets":[
          {"id":"3p-weekly","window":"weekly","remaining_fraction":0.25},
          {"id":"3p-5h","window":"5h","remaining_fraction":0.5,"reset_time":"2026-12-07T01:02:03.123Z"}
        ]},
        {"name":"Gemini Models","buckets":[
          {"id":"gemini-weekly","window":"weekly","remaining_fraction":0},
          {"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}
        ]},
        {"name":"Gemini 4 Argon","buckets":[
          {"id":"gemini-argon-wtu-weekly","window":"weekly","remaining_fraction":0.75}
        ]}
      ]}}
    }"#;

    #[test]
    fn decodes_five_buckets_in_dashboard_order_with_remaining_direction() {
        let decoded = decode(FIXTURE).unwrap();
        let ids: Vec<&str> = decoded
            .balance
            .limits
            .iter()
            .map(|l| l.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "gemini-5h",
                "gemini-weekly",
                "gemini-argon-wtu-weekly",
                "3p-5h",
                "3p-weekly"
            ]
        );
        let session = decoded.balance.limit("gemini-5h").unwrap();
        // remaining_fraction = 1 → 剩余 100%，不是 0%。
        assert_eq!(session.remaining, Some(1.0));
        assert!(session.window.is_none(), "epoch 重置时间按无重置时刻处理");
        let weekly = decoded.balance.limit("gemini-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.0));
        assert_eq!(weekly.window, None);
        let argon = decoded.balance.limit("gemini-argon-wtu-weekly").unwrap();
        assert_eq!(argon.remaining, Some(0.75));
        let other = decoded.balance.limit("3p-5h").unwrap();
        assert_eq!(other.remaining, Some(0.5));
        let reset = other.resets_at_ms.unwrap();
        assert_eq!(reset, 1_796_605_323_123);
        let window = other.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Session);
        assert_eq!(window.duration_secs, 18_000);
        assert_eq!(window.resets_at_ms, reset);
    }

    #[test]
    fn ignores_unknown_and_disabled_but_validates_enabled_buckets() {
        let valid = r#"{"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"2028-02-29T03:02:03.123456+02:00"}"#;
        let extra = r#"{"id":"future","window":{},"disabled":"unknown"},{"id":"3p-weekly","disabled":true,"remaining_fraction":"unavailable"}"#;
        let body = response(&format!("{valid},{extra}"));
        let decoded = decode(&body).unwrap();
        assert_eq!(decoded.balance.limits.len(), 1);
        let limit = &decoded.balance.limits[0];
        assert_eq!(limit.remaining, Some(1.0));
        assert_eq!(limit.resets_at_ms, Some(1_835_398_923_123));
        assert_eq!(limit.window.as_ref().unwrap().kind, WindowKind::Session);
    }

    #[test]
    fn rejects_failures_malformed_quotas_and_unknown_only_output() {
        let valid = r#"{"id":"gemini-5h","window":"5h","remaining_fraction":0.5}"#;
        let cases = vec![
            "not JSON".to_string(),
            FIXTURE.replace("SUCCESS", "ERROR"),
            FIXTURE.replace("\"name\":\"usage\"", "\"name\":\"other\""),
            response(""),
            response(r#"{"id":"future","window":"weekly","remaining_fraction":1}"#),
            response(&format!("{valid},{valid}")),
            response(r#"{"id":"3p-5h","window":"weekly","remaining_fraction":1}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":true}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":1.01}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":-0.1}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":0,"reset_time":"bad"}"#),
            response(
                r#"{"id":"3p-5h","window":"5h","remaining_fraction":0,"reset_time":"2026-02-31T10:30:00Z"}"#,
            ),
            response(
                r#"{"id":"3p-5h","window":"5h","remaining_fraction":0,"reset_time":"2026-12-06T24:15:00Z"}"#,
            ),
            response(
                r#"{"id":"3p-5h","window":"5h","remaining_fraction":0.5,"disabled":"unknown"}"#,
            ),
            "{}".to_string(),
        ];
        for body in cases {
            assert_eq!(decode(&body).unwrap_err().kind_str(), "invalid", "{body}");
        }
    }

    #[test]
    fn candidate_paths_follow_openusage_order() {
        let home = Path::new("/tmp/home");
        let paths = candidate_paths(home);
        assert_eq!(paths[0], PathBuf::from("/tmp/home/.local/bin/agy"));
        assert_eq!(paths[1], PathBuf::from("/opt/homebrew/bin/agy"));
        assert_eq!(paths[2], PathBuf::from("/usr/local/bin/agy"));
        assert_eq!(
            paths[3],
            PathBuf::from("/tmp/home/.local/share/mise/installs/antigravity-cli/global/agy")
        );
        assert_eq!(
            paths[4],
            PathBuf::from("/tmp/home/.local/share/mise/installs/antigravity-cli/latest/agy")
        );
        assert_eq!(find_executable(home), None);
    }

    #[cfg(unix)]
    fn fake_cli(script: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "yilan-agy-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("agy");
        std::fs::write(&path, script).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
        path
    }

    #[test]
    #[cfg(unix)]
    fn cli_usage_runs_with_expected_args_and_decodes_stdout() {
        let fixture = r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-5h","window":"5h","remaining_fraction":0.8,"reset_time":"2026-12-07T01:02:03.123Z"},{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.25}]}]}}}"#;
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" != \"usage\" ] || [ \"$2\" != \"--json\" ]; then exit 2; fi\ncat <<'EOF'\n{fixture}\nEOF\n"
        );
        let path = fake_cli(&script);
        let decoded = run_usage(&path, Duration::from_secs(5)).expect("fake agy output decodes");
        assert_eq!(decoded.balance.limits.len(), 2);
        assert_eq!(
            decoded.balance.limit("gemini-weekly").unwrap().remaining,
            Some(0.25)
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn cli_sign_in_failure_and_missing_binary_map_to_invalid_with_hint() {
        let script = "#!/bin/sh\necho 'Please sign in to view account usage' >&2\nexit 1\n";
        let path = fake_cli(script);
        let error = run_usage(&path, Duration::from_secs(5)).unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
        assert_eq!(error.user_message(), SIGN_IN_HINT);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();

        let missing =
            run_usage(Path::new("/nonexistent/yilan-agy"), Duration::from_secs(1)).unwrap_err();
        assert_eq!(missing.kind_str(), "invalid");
        assert_eq!(missing.user_message(), INSTALL_HINT);
    }

    #[test]
    #[cfg(unix)]
    fn cli_timeout_maps_to_transport() {
        let path = fake_cli("#!/bin/sh\nexec sleep 5\n");
        let error = run_usage(&path, Duration::from_millis(150)).unwrap_err();
        assert_eq!(error.kind_str(), "transport");
        assert!(error.user_message().contains("超时"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
