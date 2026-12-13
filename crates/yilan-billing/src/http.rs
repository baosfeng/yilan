//! HTTP 装配：reqwest 客户端（rustls + 10s 超时 + 代理）、认证头、状态码映射。

use std::time::Duration;

use reqwest::Client as HttpClient;
use yilan_core::billing::refresh::DEFAULT_RETRY_AFTER_SECS;

use crate::error::{BillingError, ErrorKind};
use crate::kinds;
use crate::proxy::ProxySpec;

/// 请求超时（秒）。
pub const TIMEOUT_SECS: u64 = 10;
/// Claude OAuth 端点要求的 beta 头。
pub const CLAUDE_BETA: &str = "oauth-2025-04-20";
/// Cursor 的 Cookie 名。
pub const CURSOR_COOKIE: &str = "WorkosCursorSessionToken";
/// Open Design 的 Cookie 名。
pub const OPEN_DESIGN_COOKIE: &str = "__Secure-better-auth.session_token";
const USER_AGENT: &str = "Yilan/0.1";

/// 一条待发请求（URL + 头，均已脱敏）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            headers: Vec::new(),
        }
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }
}

/// `reqwest` 客户端封装。
pub struct Client {
    inner: HttpClient,
    proxy: Option<ProxySpec>,
}

impl Client {
    /// 自动探测代理（env → macOS 系统代理 → 直连）。
    pub fn new() -> Result<Self, BillingError> {
        Self::with_proxy(crate::proxy::detect())
    }

    pub fn with_proxy(proxy: Option<ProxySpec>) -> Result<Self, BillingError> {
        let mut builder = HttpClient::builder()
            .timeout(Duration::from_secs(TIMEOUT_SECS))
            .user_agent(USER_AGENT);
        if let Some(spec) = proxy.as_ref() {
            let configured = reqwest::Proxy::all(spec.url().as_str())
                .map_err(|_| BillingError::new(ErrorKind::Transport, "代理配置无效"))?;
            builder = builder.proxy(configured);
        }
        let inner = builder
            .build()
            .map_err(|_| BillingError::new(ErrorKind::Transport, "HTTP 客户端初始化失败"))?;
        Ok(Self { inner, proxy })
    }

    pub fn proxy(&self) -> Option<&ProxySpec> {
        self.proxy.as_ref()
    }

    /// GET 并返回响应体；非 2xx 映射成领域错误（不把响应体拼进错误文案）。
    pub async fn get(&self, request: &HttpRequest) -> Result<String, BillingError> {
        let mut builder = self.inner.get(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let response = builder.send().await.map_err(transport_error)?;
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .map(|value| yilan_core::billing::refresh::retry_after_secs(Some(value)));
        let body = response.text().await.map_err(transport_error)?;
        if let Some(error) = error_for_status(status, retry_after) {
            return Err(error);
        }
        Ok(body)
    }
}

fn transport_error(error: reqwest::Error) -> BillingError {
    let message = if error.is_timeout() {
        "请求超时（10 秒）"
    } else {
        "网络不可达（检查网络或代理）"
    };
    BillingError::new(ErrorKind::Transport, message)
}

/// HTTP 状态码 → 领域错误（401 / 403 / 429 / 其它 4xx / 5xx）。
pub fn error_for_status(status: u16, retry_after_secs: Option<i64>) -> Option<BillingError> {
    match status {
        200..=299 => None,
        401 => Some(BillingError::new(ErrorKind::Unauthorized, "")),
        403 => Some(BillingError::new(ErrorKind::Forbidden, "")),
        429 => Some(
            BillingError::new(ErrorKind::RateLimited, "")
                .with_retry_after(retry_after_secs.unwrap_or(DEFAULT_RETRY_AFTER_SECS)),
        ),
        400..=499 => Some(BillingError::new(ErrorKind::Invalid, "")),
        _ => Some(BillingError::new(ErrorKind::Unavailable, "")),
    }
}

/// Cursor Cookie：整条 Cookie（含 `=`）原样用，纯 token 值自动补名。
pub fn cursor_cookie(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() {
        return String::new();
    }
    if value.contains('=') {
        value.to_string()
    } else {
        format!("{CURSOR_COOKIE}={value}")
    }
}

/// Open Design Cookie：整条 Cookie 原样用，纯 token 值补 `__Secure-better-auth.session_token=`。
pub fn open_design_cookie(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() {
        return String::new();
    }
    if value.contains('=') {
        value.to_string()
    } else {
        format!("{OPEN_DESIGN_COOKIE}={value}")
    }
}

/// 认证头（按 provider 方言）。
pub fn auth_headers(kind: &str, credential: &str) -> Result<Vec<(String, String)>, BillingError> {
    let token = credential.trim();
    if token.is_empty() {
        return Err(BillingError::new(ErrorKind::Unauthorized, "未配置凭据"));
    }
    let headers = match kind {
        "cursor" => vec![
            ("Cookie".to_string(), cursor_cookie(token)),
            ("Origin".to_string(), "https://cursor.com".to_string()),
            ("Referer".to_string(), "https://cursor.com/".to_string()),
        ],
        "open-design" => vec![("Cookie".to_string(), open_design_cookie(token))],
        "claude" => vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("anthropic-beta".to_string(), CLAUDE_BETA.to_string()),
        ],
        _ => vec![("Authorization".to_string(), format!("Bearer {token}"))],
    };
    Ok(headers)
}

/// 去掉尾部 `/`，空串回退到 provider 默认 base。
pub fn normalize_base(kind: &str, base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        kinds::spec(kind)
            .map(|spec| spec.base_url.to_string())
            .unwrap_or_default()
    } else {
        trimmed.to_string()
    }
}

/// 单步 provider 的请求（路径来自注册表）。
pub fn request_for(
    kind: &str,
    base_url: &str,
    credential: &str,
    range: &str,
) -> Result<HttpRequest, BillingError> {
    let spec = kinds::spec(kind)
        .ok_or_else(|| BillingError::new(ErrorKind::Invalid, "未知的 provider"))?;
    let path = spec
        .usage_path
        .ok_or_else(|| BillingError::new(ErrorKind::Invalid, "该 provider 需要多步请求"))?;
    let base = normalize_base(kind, base_url);
    let path = path.replace("{range}", range);
    let mut request = HttpRequest::get(format!("{base}{path}"));
    for (name, value) in auth_headers(kind, credential)? {
        request = request.header(&name, value);
    }
    Ok(request)
}

/// Ollama 用量请求（`/api/usage?range=&group_by=model`）。
pub fn ollama_usage_request(
    base_url: &str,
    credential: &str,
    range: &str,
) -> Result<HttpRequest, BillingError> {
    let base = normalize_base("ollama", base_url);
    let range = if range.trim().is_empty() {
        kinds::DEFAULT_USAGE_RANGE
    } else {
        range.trim()
    };
    let mut request = HttpRequest::get(format!("{base}/api/usage?range={range}&group_by=model"));
    for (name, value) in auth_headers("ollama", credential)? {
        request = request.header(&name, value);
    }
    Ok(request)
}

/// Open Design 工作区列表 / 编码计划额度请求。
pub fn open_design_request(
    base_url: &str,
    credential: &str,
    workspace_id: Option<&str>,
) -> Result<HttpRequest, BillingError> {
    let base = normalize_base("open-design", base_url);
    let path = match workspace_id {
        Some(id) => format!("/api/v1/workspaces/{id}/billing/coding-plan-usage"),
        None => "/api/v1/workspaces".to_string(),
    };
    let mut request = HttpRequest::get(format!("{base}{path}"));
    for (name, value) in auth_headers("open-design", credential)? {
        request = request.header(&name, value);
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping_matches_contract() {
        assert!(error_for_status(200, None).is_none());
        assert_eq!(
            error_for_status(401, None).unwrap().kind_str(),
            "unauthorized"
        );
        assert_eq!(error_for_status(403, None).unwrap().kind_str(), "forbidden");
        assert_eq!(
            error_for_status(429, None).unwrap().kind_str(),
            "rate_limited"
        );
        assert_eq!(
            error_for_status(429, None).unwrap().retry_after_secs,
            Some(60)
        );
        assert_eq!(
            error_for_status(429, Some(30)).unwrap().retry_after_secs,
            Some(30)
        );
        assert_eq!(error_for_status(404, None).unwrap().kind_str(), "invalid");
        assert_eq!(
            error_for_status(500, None).unwrap().kind_str(),
            "unavailable"
        );
        assert_eq!(
            error_for_status(503, None).unwrap().kind_str(),
            "unavailable"
        );
    }

    #[test]
    fn cursor_cookie_accepts_token_and_whole_cookie() {
        assert_eq!(cursor_cookie("abc123"), "WorkosCursorSessionToken=abc123");
        assert_eq!(
            cursor_cookie("WorkosCursorSessionToken=abc123"),
            "WorkosCursorSessionToken=abc123"
        );
        assert_eq!(cursor_cookie("a=1; b=2"), "a=1; b=2");
        assert_eq!(cursor_cookie("   "), "");
    }

    #[test]
    fn open_design_cookie_accepts_token_and_whole_cookie() {
        assert_eq!(
            open_design_cookie("tok"),
            "__Secure-better-auth.session_token=tok"
        );
        assert_eq!(
            open_design_cookie("__Secure-better-auth.session_token=tok"),
            "__Secure-better-auth.session_token=tok"
        );
    }

    #[test]
    fn auth_headers_per_provider_dialect() {
        let claude = auth_headers("claude", "oauth-token").unwrap();
        assert!(claude.contains(&(
            "Authorization".to_string(),
            "Bearer oauth-token".to_string()
        )));
        assert!(claude.contains(&("anthropic-beta".to_string(), CLAUDE_BETA.to_string())));

        let cursor = auth_headers("cursor", "tok").unwrap();
        assert_eq!(cursor[0].0, "Cookie");
        assert!(cursor.iter().any(|(name, _)| name == "Origin"));
        assert!(cursor.iter().any(|(name, _)| name == "Referer"));

        let open_design = auth_headers("open-design", "tok").unwrap();
        assert_eq!(
            open_design.len(),
            1,
            "Open Design 只带 Cookie，Bearer 一律 401"
        );
        assert_eq!(open_design[0].0, "Cookie");

        assert_eq!(
            auth_headers("deepseek", "  ").unwrap_err().kind_str(),
            "unauthorized"
        );
    }

    #[test]
    fn request_building_uses_registry_and_base_override() {
        let default = request_for("deepseek", "", "sk-x", "").unwrap();
        assert_eq!(default.url, "https://api.deepseek.com/user/balance");
        assert!(default
            .headers
            .iter()
            .any(|(name, _)| name == "Authorization"));

        let custom = request_for("deepseek", "https://proxy.local/", "sk-x", "").unwrap();
        assert_eq!(custom.url, "https://proxy.local/user/balance");

        assert!(
            request_for("open-design", "", "tok", "").is_err(),
            "Open Design 是多步请求"
        );
        assert!(request_for("unknown", "", "tok", "").is_err());
    }

    #[test]
    fn ollama_usage_url_has_range_and_group_by() {
        let request = ollama_usage_request("", "sk-x", "7d").unwrap();
        assert_eq!(
            request.url,
            "https://ollama.com/api/usage?range=7d&group_by=model"
        );
        let default = ollama_usage_request("", "sk-x", "").unwrap();
        assert!(default.url.contains("range=24h"));
    }
}
