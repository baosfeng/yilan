//! HTTP 装配：reqwest 客户端（rustls + 10s 超时 + 代理）、认证头、状态码映射。

use std::time::Duration;

use reqwest::Client as HttpClient;
use yilan_core::billing::refresh::DEFAULT_RETRY_AFTER_SECS;

use crate::error::{BillingError, ErrorKind};
use crate::kinds;
use crate::providers::deepseek;
use crate::proxy::ProxySpec;

/// 请求超时（秒）。
pub const TIMEOUT_SECS: u64 = 10;
/// DeepSeek 平台端点超时（秒）：平台偶发慢响应，比通用 10s 宽一点。
pub const PLATFORM_TIMEOUT_SECS: u64 = 15;
/// DeepSeek 平台站点。
pub const DEEPSEEK_PLATFORM_BASE: &str = "https://platform.deepseek.com";
/// 平台端点要求的时区偏移（秒，CST）。
pub const DEEPSEEK_PLATFORM_TZ: &str = "28800";
/// WAF 拦截（429 + HTML）时的错误文案。
pub const WAF_RATE_LIMITED: &str = "被平台风控拦截，请降低刷新频率";
/// 平台端点要求的浏览器 UA（缺了会被 WAF 拦）。
const CHROME_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
/// 平台端点要求的固定 header（实测：缺任何一个都会被 WAF 拦）。
const PLATFORM_HEADERS: [(&str, &str); 7] = [
    ("accept", "*/*"),
    ("referer", "https://platform.deepseek.com/usage"),
    ("x-client-platform", "web"),
    ("x-client-version", "1.0.1"),
    ("x-client-locale", "zh_CN"),
    ("x-client-timezone-offset", "28800"),
    ("x-client-bundle-id", "com.deepseek.chat"),
];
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
    /// 单请求超时（秒）；`None` = 用客户端默认。
    pub timeout_secs: Option<u64>,
    /// POST body；`None` = GET（Amp / Devin / Muse 是 JSON-RPC 风格的 POST）。
    pub body: Option<String>,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            headers: Vec::new(),
            timeout_secs: None,
            body: None,
        }
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    pub fn with_timeout_secs(mut self, secs: u64) -> Self {
        self.timeout_secs = Some(secs);
        self
    }

    /// 带 body → 用 POST 发送。
    pub fn with_body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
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
        self.send(request).await
    }

    /// 发请求并返回响应体：有 body 时 POST，否则 GET；非 2xx 映射成领域错误。
    pub async fn send(&self, request: &HttpRequest) -> Result<String, BillingError> {
        let mut builder = match request.body.as_deref() {
            Some(body) => self.inner.post(&request.url).body(body.to_string()),
            None => self.inner.get(&request.url),
        };
        if let Some(secs) = request.timeout_secs {
            builder = builder.timeout(Duration::from_secs(secs));
        }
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
        if let Some(error) = error_for_status_body(status, retry_after, &body) {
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
    error_for_status_body(status, retry_after_secs, "")
}

/// 同 `error_for_status`，但能看响应体：429 + HTML 是 WAF 风控页（不是接口的 JSON 限流）。
pub fn error_for_status_body(
    status: u16,
    retry_after_secs: Option<i64>,
    body: &str,
) -> Option<BillingError> {
    match status {
        200..=299 => None,
        401 => Some(BillingError::new(ErrorKind::Unauthorized, "")),
        403 => Some(BillingError::new(ErrorKind::Forbidden, "")),
        429 => Some(
            BillingError::new(
                ErrorKind::RateLimited,
                if is_html_body(body) {
                    WAF_RATE_LIMITED
                } else {
                    ""
                },
            )
            .with_retry_after(retry_after_secs.unwrap_or(DEFAULT_RETRY_AFTER_SECS)),
        ),
        // Grok 团队账号没有个人额度：412 + error 文案含 no personal team。
        412 if is_no_personal_team(body) => Some(BillingError::new(
            ErrorKind::Forbidden,
            "团队账号没有个人额度",
        )),
        400..=499 => Some(BillingError::new(ErrorKind::Invalid, "")),
        _ => Some(BillingError::new(ErrorKind::Unavailable, "")),
    }
}

fn is_no_personal_team(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(serde_json::Value::as_str)
                .map(str::to_ascii_lowercase)
        })
        .is_some_and(|error| error.contains("no personal team"))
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
        // Copilot 只认 `token` 方案（不是 Bearer），并要带 Copilot 客户端的版本头。
        "copilot" => vec![
            ("Authorization".to_string(), format!("token {token}")),
            ("Accept".to_string(), "application/json".to_string()),
            ("Editor-Version".to_string(), "vscode/1.96.2".to_string()),
            (
                "Editor-Plugin-Version".to_string(),
                "copilot-chat/0.26.7".to_string(),
            ),
            (
                "User-Agent".to_string(),
                "GitHubCopilotChat/0.26.7".to_string(),
            ),
            ("X-Github-Api-Version".to_string(), "2025-04-01".to_string()),
        ],
        "grok" => vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("X-XAI-Token-Auth".to_string(), "xai-grok-cli".to_string()),
            ("Accept".to_string(), "application/json".to_string()),
        ],
        "zai" => vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("Accept".to_string(), "application/json".to_string()),
        ],
        "amp" => vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("Accept".to_string(), "application/json".to_string()),
        ],
        "muse" => vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("Accept".to_string(), "application/json".to_string()),
            ("x-api-version".to_string(), MUSE_API_VERSION.to_string()),
        ],
        "claude" => vec![
            ("Authorization".to_string(), format!("Bearer {token}")),
            ("anthropic-beta".to_string(), CLAUDE_BETA.to_string()),
        ],
        _ => vec![("Authorization".to_string(), format!("Bearer {token}"))],
    };
    Ok(headers)
}

/// 响应体是不是 HTML（WAF 拦截页）。
pub fn is_html_body(body: &str) -> bool {
    body.trim_start().starts_with('<')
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
    match kind {
        "amp" => return amp_request(base_url, credential),
        "devin" => return devin_request(base_url, credential),
        "muse" => return muse_request(base_url, credential),
        _ => {}
    }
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

/// Amp 余额 JSON-RPC over HTTP：`POST /api/internal?userDisplayBalanceInfo`。
pub const AMP_BALANCE_PATH: &str = "/api/internal?userDisplayBalanceInfo";
/// Amp 请求体（与 `amp usage` 同一条 RPC）。
pub const AMP_BALANCE_BODY: &str = r#"{"method":"userDisplayBalanceInfo","params":{}}"#;

/// Amp 额度请求：Bearer access token + JSON body。
pub fn amp_request(base_url: &str, credential: &str) -> Result<HttpRequest, BillingError> {
    let mut request = HttpRequest::get(format!(
        "{}{}",
        normalize_base("amp", base_url),
        AMP_BALANCE_PATH
    ))
    .with_body(AMP_BALANCE_BODY);
    for (name, value) in auth_headers("amp", credential)? {
        request = request.header(&name, value);
    }
    Ok(request)
}

/// Devin 会话 token 前缀（Devin CLI 登录返回裸 token 时由客户端补上）。
pub const DEVIN_SESSION_TOKEN_PREFIX: &str = "devin-session-token$";
/// Devin CLI 的 cloud compat 版本（OpenUsage 固定在 1.108.2）。
pub const DEVIN_CLOUD_COMPAT_VERSION: &str = "1.108.2";
/// Devin GetUserStatus 路径（Connect RPC over HTTP JSON）。
pub const DEVIN_USER_STATUS_PATH: &str =
    "/exa.seat_management_pb.SeatManagementService/GetUserStatus";

/// Devin 额度请求：Connect POST，apiKey 在 metadata JSON 里（不是 Authorization 头）。
pub fn devin_request(base_url: &str, credential: &str) -> Result<HttpRequest, BillingError> {
    let raw = credential.trim();
    if raw.is_empty() {
        return Err(BillingError::new(ErrorKind::Unauthorized, "未配置凭据"));
    }
    let token = if raw.starts_with(DEVIN_SESSION_TOKEN_PREFIX) {
        raw.to_string()
    } else {
        format!("{DEVIN_SESSION_TOKEN_PREFIX}{raw}")
    };
    let body = serde_json::json!({
        "metadata": {
            "apiKey": token,
            "ideName": "devin",
            "ideVersion": DEVIN_CLOUD_COMPAT_VERSION,
            "extensionName": "devin",
            "extensionVersion": DEVIN_CLOUD_COMPAT_VERSION,
            "locale": "en",
        }
    });
    Ok(HttpRequest::get(format!(
        "{}{}",
        normalize_base("devin", base_url),
        DEVIN_USER_STATUS_PATH
    ))
    .header("Content-Type", "application/json")
    .header("Connect-Protocol-Version", "1")
    .with_body(body.to_string()))
}

/// Muse Code key 路径。
pub const MUSE_KEY_PATH: &str = "/muse-code/key";
/// Muse key 接口的 API 版本头。
pub const MUSE_API_VERSION: &str = "1.0.0";
/// Muse 请求体（与 Muse CLI 启动时一致）。
pub const MUSE_KEY_BODY: &str = r#"{"onboard":false}"#;

/// Muse Code 额度请求：Bearer token + x-api-version + JSON body。
pub fn muse_request(base_url: &str, credential: &str) -> Result<HttpRequest, BillingError> {
    let mut request = HttpRequest::get(format!(
        "{}{}",
        normalize_base("muse", base_url),
        MUSE_KEY_PATH
    ))
    .with_body(MUSE_KEY_BODY);
    for (name, value) in auth_headers("muse", credential)? {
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

/// DeepSeek 平台的两个用量端点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformEndpoint {
    /// token 用量（按 key × model × 天桶）。
    Amount,
    /// 花费金额（按币种分组）。
    Cost,
}

impl PlatformEndpoint {
    fn path(self) -> &'static str {
        match self {
            PlatformEndpoint::Amount => "/api/v0/usage/by_api_key/amount",
            PlatformEndpoint::Cost => "/api/v0/usage/by_api_key/cost",
        }
    }
}

/// DeepSeek 平台用量请求：会话 Bearer + 必需 header + Cookie（可选）+ 15s 超时。
pub fn deepseek_platform_request(
    endpoint: PlatformEndpoint,
    start_secs: i64,
    end_secs: i64,
    credential: &str,
) -> Result<HttpRequest, BillingError> {
    let parsed = deepseek::parse_platform_credential(credential);
    if parsed.token.is_empty() {
        return Err(BillingError::new(ErrorKind::Unauthorized, "未配置凭据"));
    }
    let mut request = HttpRequest::get(format!(
        "{DEEPSEEK_PLATFORM_BASE}{}?start={start_secs}&end={end_secs}&tz={DEEPSEEK_PLATFORM_TZ}",
        endpoint.path()
    ))
    .with_timeout_secs(PLATFORM_TIMEOUT_SECS)
    .header("user-agent", CHROME_UA)
    .header("Authorization", format!("Bearer {}", parsed.token));
    for (name, value) in PLATFORM_HEADERS {
        request = request.header(name, value);
    }
    if let Some(cookie) = parsed.cookie {
        request = request.header("cookie", cookie);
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

    #[test]
    fn deepseek_platform_request_carries_window_headers_and_timeout() {
        let request = deepseek_platform_request(
            PlatformEndpoint::Amount,
            1_796_572_800,
            1_797_177_600,
            "token=fake-session-token; cookie=smidV2=fake",
        )
        .unwrap();
        assert_eq!(
            request.url,
            "https://platform.deepseek.com/api/v0/usage/by_api_key/amount?start=1796572800&end=1797177600&tz=28800"
        );
        assert_eq!(request.timeout_secs, Some(PLATFORM_TIMEOUT_SECS));
        for name in [
            "accept",
            "referer",
            "x-client-platform",
            "x-client-version",
            "x-client-locale",
            "x-client-timezone-offset",
            "x-client-bundle-id",
            "user-agent",
            "Authorization",
        ] {
            assert!(
                request
                    .headers
                    .iter()
                    .any(|(key, _)| key.eq_ignore_ascii_case(name)),
                "缺 header {name}"
            );
        }
        let cookie = request
            .headers
            .iter()
            .find(|(key, _)| key == "cookie")
            .expect("带 cookie");
        assert_eq!(cookie.1, "smidV2=fake");
        assert!(!request.url.contains("fake-session-token"), "凭据不进 URL");

        let cost = deepseek_platform_request(PlatformEndpoint::Cost, 1, 2, "token=fake").unwrap();
        assert!(cost.url.contains("/cost?start=1&end=2&tz=28800"));
        assert!(deepseek_platform_request(PlatformEndpoint::Amount, 1, 2, "   ").is_err());
    }

    #[test]
    fn waf_html_429_maps_to_rate_limited_with_human_text() {
        let error = error_for_status_body(429, None, "<!DOCTYPE html><html>waf</html>").unwrap();
        assert_eq!(error.kind_str(), "rate_limited");
        assert_eq!(error.user_message(), WAF_RATE_LIMITED);
        assert_eq!(error.retry_after_secs, Some(60));

        let json = error_for_status_body(429, Some(30), r#"{"code":429}"#).unwrap();
        assert_eq!(json.kind_str(), "rate_limited");
        assert_eq!(json.message, "", "JSON 限流保持默认文案");
        assert!(is_html_body("<html>"));
        assert!(!is_html_body("{\"code\":0}"));
    }

    #[test]
    fn new_provider_auth_dialects() {
        let copilot = auth_headers("copilot", "gho_tok").unwrap();
        assert!(copilot.contains(&("Authorization".to_string(), "token gho_tok".to_string())));
        assert!(copilot.iter().any(|(name, _)| name == "Editor-Version"));
        assert!(copilot
            .iter()
            .any(|(name, _)| name == "X-Github-Api-Version"));

        let grok = auth_headers("grok", "tok").unwrap();
        assert!(grok.contains(&("X-XAI-Token-Auth".to_string(), "xai-grok-cli".to_string())));
        assert!(grok.contains(&("Authorization".to_string(), "Bearer tok".to_string())));

        let zai = auth_headers("zai", "tok").unwrap();
        assert!(zai.contains(&("Authorization".to_string(), "Bearer tok".to_string())));

        assert_eq!(
            auth_headers("grok", "  ").unwrap_err().kind_str(),
            "unauthorized"
        );
        // Gemini 无 HTTP 请求：request_for 明确失败而不是拼一个假 URL。
        assert!(request_for("gemini", "", "tok", "").is_err());
    }

    #[test]
    fn request_urls_for_new_providers_use_registry() {
        assert_eq!(
            request_for("copilot", "", "tok", "").unwrap().url,
            "https://api.github.com/copilot_internal/user"
        );
        assert_eq!(
            request_for("zai", "", "tok", "").unwrap().url,
            "https://api.z.ai/api/monitor/usage/quota/limit"
        );
        assert_eq!(
            request_for("grok", "", "tok", "").unwrap().url,
            "https://cli-chat-proxy.grok.com/v1/billing?format=credits"
        );
        assert_eq!(
            request_for("grok", "http://127.0.0.1:9/", "tok", "")
                .unwrap()
                .url,
            "http://127.0.0.1:9/v1/billing?format=credits"
        );
    }

    #[test]
    fn grok_team_412_is_forbidden_with_message() {
        let team = error_for_status_body(
            412,
            None,
            r#"{"error":"This team has no personal team quota"}"#,
        )
        .unwrap();
        assert_eq!(team.kind_str(), "forbidden");
        assert_eq!(team.user_message(), "团队账号没有个人额度");
        let other = error_for_status_body(412, None, r#"{"error":"precondition failed"}"#).unwrap();
        assert_eq!(other.kind_str(), "invalid");
    }

    #[test]
    fn amp_request_is_json_rpc_post_with_bearer() {
        let request = request_for("amp", "", "amp-token", "").unwrap();
        assert_eq!(
            request.url,
            "https://ampcode.com/api/internal?userDisplayBalanceInfo"
        );
        assert_eq!(request.body.as_deref(), Some(AMP_BALANCE_BODY));
        assert!(request
            .headers
            .contains(&("Authorization".to_string(), "Bearer amp-token".to_string())));
        assert!(request
            .headers
            .contains(&("Accept".to_string(), "application/json".to_string())));
        assert!(!request.url.contains("amp-token"));
        assert_eq!(
            amp_request("", "  ").unwrap_err().kind_str(),
            "unauthorized"
        );
        let custom = amp_request("http://127.0.0.1:9/", "tok").unwrap();
        assert!(custom.url.starts_with("http://127.0.0.1:9/api/internal"));
    }

    #[test]
    fn devin_request_puts_prefixed_token_in_metadata_body_only() {
        let request = request_for("devin", "", "raw-token", "").unwrap();
        assert_eq!(
            request.url,
            "https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus"
        );
        assert!(request
            .headers
            .contains(&("Connect-Protocol-Version".to_string(), "1".to_string())));
        assert!(request
            .headers
            .contains(&("Content-Type".to_string(), "application/json".to_string())));
        assert!(request
            .headers
            .iter()
            .all(|(name, _)| !name.eq_ignore_ascii_case("authorization")));
        let body: serde_json::Value =
            serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
        let metadata = &body["metadata"];
        assert_eq!(metadata["apiKey"], "devin-session-token$raw-token");
        assert_eq!(metadata["ideName"], "devin");
        assert_eq!(metadata["ideVersion"], "1.108.2");
        assert_eq!(metadata["extensionName"], "devin");
        assert_eq!(metadata["extensionVersion"], "1.108.2");
        assert_eq!(metadata["locale"], "en");
        assert!(!request.url.contains("raw-token"));

        let prefixed = devin_request("", "devin-session-token$already").unwrap();
        let body: serde_json::Value =
            serde_json::from_str(prefixed.body.as_deref().unwrap()).unwrap();
        assert_eq!(
            body["metadata"]["apiKey"], "devin-session-token$already",
            "已带前缀不重复加"
        );
        assert_eq!(
            devin_request("", "  ").unwrap_err().kind_str(),
            "unauthorized"
        );
    }

    #[test]
    fn muse_request_carries_bearer_version_header_and_onboard_body() {
        let request = request_for("muse", "", "dca:token", "").unwrap();
        assert_eq!(request.url, "https://api.meta.ai/muse-code/key");
        assert_eq!(request.body.as_deref(), Some(MUSE_KEY_BODY));
        assert!(request
            .headers
            .contains(&("Authorization".to_string(), "Bearer dca:token".to_string())));
        assert!(request
            .headers
            .contains(&("x-api-version".to_string(), "1.0.0".to_string())));
        assert!(request
            .headers
            .contains(&("Accept".to_string(), "application/json".to_string())));
        assert_eq!(muse_request("", "").unwrap_err().kind_str(), "unauthorized");
    }
}
