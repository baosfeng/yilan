//! 错误分类：与契约的 `error_kind` 一一对应。

use std::fmt;

/// 领域错误类别（字符串即契约 `error_kind`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// 401：凭据无效 / 过期。
    Unauthorized,
    /// 403：凭据无权访问。
    Forbidden,
    /// 429：频率限制（带 `Retry-After`）。
    RateLimited,
    /// 5xx：服务端暂时不可用。
    Unavailable,
    /// 4xx 其它 / 响应形态不符。
    Invalid,
    /// 网络不可达 / 超时。
    Transport,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Unauthorized => "unauthorized",
            ErrorKind::Forbidden => "forbidden",
            ErrorKind::RateLimited => "rate_limited",
            ErrorKind::Unavailable => "unavailable",
            ErrorKind::Invalid => "invalid",
            ErrorKind::Transport => "transport",
        }
    }

    /// 人话文案（错误明细为空时兜底）。
    pub fn user_message(self) -> &'static str {
        match self {
            ErrorKind::Unauthorized => "凭据无效或已过期，请重新填写",
            ErrorKind::Forbidden => "该凭据无权读取额度",
            ErrorKind::RateLimited => "请求过于频繁，稍后自动重试",
            ErrorKind::Unavailable => "服务端暂时不可用，稍后自动重试",
            ErrorKind::Invalid => "接口返回异常（端点可能已变更）",
            ErrorKind::Transport => "网络不可达（检查网络或代理）",
        }
    }
}

/// 解码错误（纯函数只产出这个）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeError {
    kind: ErrorKind,
    message: String,
}

impl DecodeError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Invalid, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Forbidden, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(ErrorKind::Unauthorized, "")
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unavailable, message)
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// 契约 error_kind 字符串。
    pub fn kind_str(&self) -> &'static str {
        self.kind.as_str()
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() {
            f.write_str(self.kind.user_message())
        } else {
            f.write_str(&self.message)
        }
    }
}

impl std::error::Error for DecodeError {}

/// 一次拉取的领域错误（HTTP 状态已经过映射）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillingError {
    pub kind: ErrorKind,
    /// 明细文案；空串表示用 `kind.user_message()`。
    pub message: String,
    /// 429 的 `Retry-After`（秒）。
    pub retry_after_secs: Option<i64>,
}

impl BillingError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            retry_after_secs: None,
        }
    }

    pub fn with_retry_after(mut self, retry_after_secs: i64) -> Self {
        self.retry_after_secs = Some(retry_after_secs);
        self
    }

    /// 契约 `error_kind` 字符串。
    pub fn kind_str(&self) -> &'static str {
        self.kind.as_str()
    }

    /// 直接给用户看的文案。
    pub fn user_message(&self) -> &str {
        if self.message.is_empty() {
            self.kind.user_message()
        } else {
            &self.message
        }
    }
}

impl From<DecodeError> for BillingError {
    fn from(error: DecodeError) -> Self {
        Self {
            kind: error.kind,
            message: error.message,
            retry_after_secs: None,
        }
    }
}

impl fmt::Display for BillingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind_str(), self.user_message())
    }
}

impl std::error::Error for BillingError {}

/// 凭据脱敏：日志 / 错误文案里一律 `sk-…` 形态，绝不出现原值。
pub fn redact_secret(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "—".to_string();
    }
    let prefix = trimmed.split('-').next().unwrap_or("");
    if !prefix.is_empty() && prefix.len() <= 4 && prefix.len() < trimmed.len() {
        format!("{prefix}-…")
    } else {
        "…".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_strings_match_contract() {
        assert_eq!(ErrorKind::Unauthorized.as_str(), "unauthorized");
        assert_eq!(ErrorKind::Forbidden.as_str(), "forbidden");
        assert_eq!(ErrorKind::RateLimited.as_str(), "rate_limited");
        assert_eq!(ErrorKind::Unavailable.as_str(), "unavailable");
        assert_eq!(ErrorKind::Invalid.as_str(), "invalid");
        assert_eq!(ErrorKind::Transport.as_str(), "transport");
    }

    #[test]
    fn decode_error_converts_to_billing_error() {
        let error: BillingError = DecodeError::forbidden("当前账号未开通编码计划").into();
        assert_eq!(error.kind_str(), "forbidden");
        assert_eq!(error.user_message(), "当前账号未开通编码计划");
        assert_eq!(error.retry_after_secs, None);
    }

    #[test]
    fn empty_message_falls_back_to_kind_text() {
        let error = BillingError::new(ErrorKind::Unauthorized, "");
        assert_eq!(error.user_message(), "凭据无效或已过期，请重新填写");
    }

    #[test]
    fn redaction_never_leaks_full_secret() {
        assert_eq!(redact_secret("sk-abcdef123456"), "sk-…");
        assert_eq!(redact_secret("  Bearer abcdef  "), "…");
        assert_eq!(redact_secret(""), "—");
        assert_eq!(redact_secret("abc"), "…");
    }
}
