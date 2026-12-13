//! 代理探测：环境变量 → macOS 系统代理（`scutil --proxy`）→ 直连。
//!
//! 打包后的 app 从 Finder 启动时不继承 shell 环境变量，所以环境变量往往是空的；
//! macOS 的「系统设置 → 网络 → 代理」是唯一还能拿到的来源。

use std::fmt;

/// 代理规格（host + port，统一按 http 代理使用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxySpec {
    pub host: String,
    pub port: u16,
}

impl ProxySpec {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
        }
    }

    /// reqwest / 日志用 URL（不含凭据）。
    pub fn url(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }
}

impl fmt::Display for ProxySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.url())
    }
}

/// 环境变量代理：`HTTPS_PROXY` > `HTTP_PROXY` > `ALL_PROXY`（大小写都试）。
pub fn proxy_from_env<F>(lookup: F) -> Option<ProxySpec>
where
    F: Fn(&str) -> Option<String>,
{
    const KEYS: [[&str; 2]; 3] = [
        ["HTTPS_PROXY", "https_proxy"],
        ["HTTP_PROXY", "http_proxy"],
        ["ALL_PROXY", "all_proxy"],
    ];
    for pair in KEYS {
        for key in pair {
            if let Some(raw) = lookup(key) {
                if let Some(spec) = parse_proxy_url(&raw) {
                    return Some(spec);
                }
            }
        }
    }
    None
}

/// 解析代理 URL（`http://host:port`、`host:port`、带账号密码都接受）。
pub fn parse_proxy_url(raw: &str) -> Option<ProxySpec> {
    let mut value = raw.trim();
    if value.is_empty() {
        return None;
    }
    if let Some((_, rest)) = value.split_once("://") {
        value = rest;
    }
    let authority = value.split('/').next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = authority.rsplit_once(':')?;
    let host = host.trim_matches(|ch| ch == '[' || ch == ']');
    if host.is_empty() {
        return None;
    }
    let port = port.parse::<u16>().ok().filter(|port| *port > 0)?;
    Some(ProxySpec::new(host, port))
}

/// 解析 `scutil --proxy` 输出：优先 HTTPS，其次 HTTP（都要 `Enable : 1`）。
///
/// 典型输出：
/// ```text
/// <dictionary> {
///   HTTPEnable : 1
///   HTTPPort : 7890
///   HTTPProxy : 127.0.0.1
///   HTTPSEnable : 1
///   HTTPSPort : 7890
///   HTTPSProxy : 127.0.0.1
/// }
/// ```
pub fn parse_scutil_proxy(output: &str) -> Option<ProxySpec> {
    fn field<'a>(output: &'a str, key: &str) -> Option<&'a str> {
        output.lines().find_map(|line| {
            let (name, value) = line.trim().split_once(':')?;
            if name.trim() == key {
                Some(value.trim())
            } else {
                None
            }
        })
    }

    const CANDIDATES: [[&str; 3]; 2] = [
        ["HTTPSProxy", "HTTPSPort", "HTTPSEnable"],
        ["HTTPProxy", "HTTPPort", "HTTPEnable"],
    ];
    for [host_key, port_key, enable_key] in CANDIDATES {
        if field(output, enable_key) != Some("1") {
            continue;
        }
        let host = match field(output, host_key) {
            Some(host) if !host.is_empty() => host,
            _ => continue,
        };
        let port = match field(output, port_key).and_then(|value| value.parse::<u16>().ok()) {
            Some(port) if port > 0 => port,
            _ => continue,
        };
        return Some(ProxySpec::new(host, port));
    }
    None
}

/// 探测代理：环境变量优先，其次系统代理；都没有 → `None`（直连）。
pub fn detect() -> Option<ProxySpec> {
    proxy_from_env(|key| std::env::var(key).ok()).or_else(system_proxy)
}

/// macOS 系统代理（`scutil --proxy`）；其它平台返回 `None`。
///
/// 运行时判断而非 `#[cfg]`：这一行平台差异不值得引入条件编译分支，
/// 后续 M8 设置页接管时代理来源统一走 `detect()`。
pub fn system_proxy() -> Option<ProxySpec> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let output = std::process::Command::new("scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_scutil_proxy(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCUTIL: &str = "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n  }\n  FTPPassive : 1\n  HTTPEnable : 1\n  HTTPPort : 7890\n  HTTPProxy : 127.0.0.1\n  HTTPSEnable : 1\n  HTTPSPort : 7890\n  HTTPSProxy : 127.0.0.1\n  ProxyAutoConfigEnable : 0\n  SOCKSEnable : 0\n}\n";

    #[test]
    fn scutil_prefers_https() {
        let spec = parse_scutil_proxy(SCUTIL).unwrap();
        assert_eq!(spec, ProxySpec::new("127.0.0.1", 7890));
    }

    #[test]
    fn scutil_falls_back_to_http_and_requires_enable() {
        let output = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 8080\n  HTTPProxy : proxy.local\n  HTTPSEnable : 0\n  HTTPSPort : 9999\n  HTTPSProxy : ignored.local\n}\n";
        assert_eq!(
            parse_scutil_proxy(output),
            Some(ProxySpec::new("proxy.local", 8080))
        );

        let disabled =
            "<dictionary> {\n  HTTPEnable : 0\n  HTTPPort : 8080\n  HTTPProxy : proxy.local\n}\n";
        assert_eq!(parse_scutil_proxy(disabled), None);
        assert_eq!(parse_scutil_proxy(""), None);
    }

    #[test]
    fn env_priority_and_case() {
        let specs = |key: &str| match key {
            "HTTPS_PROXY" => Some("http://10.0.0.1:1080".to_string()),
            "http_proxy" => Some("10.0.0.2:8080".to_string()),
            _ => None,
        };
        assert_eq!(
            proxy_from_env(specs),
            Some(ProxySpec::new("10.0.0.1", 1080))
        );

        let only_lower = |key: &str| {
            if key == "http_proxy" {
                Some("10.0.0.2:8080".to_string())
            } else {
                None
            }
        };
        assert_eq!(
            proxy_from_env(only_lower),
            Some(ProxySpec::new("10.0.0.2", 8080))
        );
        assert_eq!(proxy_from_env(|_| None), None);
    }

    #[test]
    fn proxy_url_forms() {
        assert_eq!(
            parse_proxy_url("http://127.0.0.1:7890"),
            Some(ProxySpec::new("127.0.0.1", 7890))
        );
        assert_eq!(
            parse_proxy_url("127.0.0.1:7890"),
            Some(ProxySpec::new("127.0.0.1", 7890))
        );
        assert_eq!(
            parse_proxy_url("socks5://user:pass@proxy.local:1080"),
            Some(ProxySpec::new("proxy.local", 1080))
        );
        assert_eq!(
            parse_proxy_url("[::1]:7890"),
            Some(ProxySpec::new("::1", 7890))
        );
        assert_eq!(parse_proxy_url("127.0.0.1"), None);
        assert_eq!(parse_proxy_url("127.0.0.1:0"), None);
        assert_eq!(parse_proxy_url("  "), None);
    }
}
