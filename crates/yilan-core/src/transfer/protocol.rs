//! 互传协议层：端口、路由、错误码、响应信封与请求/响应报文。
//!
//! 冻结源 `docs/15-M7契约.md` §2.1–2.6：路径、错误码、camelCase 字段名一个都不能改。
//! 本模块零 IO：只做字符串/结构体层面的解析与序列化。

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::transfer::hex;
use crate::transfer::message::Cap;

/// 发现 UDP 端口（组播 + 广播共用）。
pub const DISCOVERY_PORT: u16 = 53318;
/// 发现组播地址 239.255.77.77。
pub const DISCOVERY_MULTICAST: [u8; 4] = [239, 255, 77, 77];
/// 传输 HTTP 端口区间 53319…53328（递增顺延）。
pub const HTTP_PORT_START: u16 = 53319;
pub const HTTP_PORT_END: u16 = 53328;

/// 块大小 64 KiB：内存占用与文件大小无关。
pub const CHUNK_BYTES: usize = 64 * 1024;
/// 确认超时 60s（契约 §2.7，实现记录里的 30s 已过期）。
pub const CONFIRM_TIMEOUT_MS: i64 = 60_000;
/// 无字节进展 60s 判超时。
pub const NO_PROGRESS_TIMEOUT_MS: i64 = 60_000;
/// JSON body 上限 1 MiB、HTTP head 上限 64 KiB。
pub const MAX_JSON_BODY_BYTES: usize = 1024 * 1024;
pub const MAX_HTTP_HEAD_BYTES: usize = 64 * 1024;
/// UDP 报文上限 4 KiB（契约 §3-5）。
pub const MAX_UDP_PAYLOAD_BYTES: usize = 4096;

/// HTTP 方法（枚举只收互传用到的三种）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            _ => None,
        }
    }
}

/// 7 条冻结路由：5 条 `/api/v1/*` + 2 条扫码页（唯一不带前缀）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Info,
    Offer,
    OfferStatus,
    Upload,
    Cancel,
    Scan,
    ScanUpload,
}

impl Route {
    pub const ALL: [Route; 7] = [
        Route::Info,
        Route::Offer,
        Route::OfferStatus,
        Route::Upload,
        Route::Cancel,
        Route::Scan,
        Route::ScanUpload,
    ];

    /// 冻结路径，逐字对应契约 §2.3。
    pub fn path(self) -> &'static str {
        match self {
            Self::Info => "/api/v1/info",
            Self::Offer => "/api/v1/offer",
            Self::OfferStatus => "/api/v1/offer/status",
            Self::Upload => "/api/v1/upload",
            Self::Cancel => "/api/v1/cancel",
            Self::Scan => "/scan",
            Self::ScanUpload => "/scan/upload",
        }
    }

    pub fn method(self) -> Method {
        match self {
            Self::Info | Self::OfferStatus | Self::Scan => Method::Get,
            Self::Offer | Self::Cancel | Self::ScanUpload => Method::Post,
            Self::Upload => Method::Put,
        }
    }

    /// 扫码页是唯一不带 `/api/v1` 前缀的路由。
    pub fn has_api_prefix(self) -> bool {
        matches!(
            self,
            Self::Info | Self::Offer | Self::OfferStatus | Self::Upload | Self::Cancel
        )
    }

    /// 按路径反查（不含 query）；方法不匹配视为未知路由。
    pub fn resolve(method: Method, target: &str) -> Option<Self> {
        let path = target.split('?').next().unwrap_or(target);
        Self::ALL
            .into_iter()
            .find(|route| route.path() == path && route.method() == method)
    }
}

/// 冻结错误码（契约 §2.6）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    Success,
    Unknown,
    Unauthorized,
    SessionMissing,
    OffsetMismatch,
    DiskFull,
    ChecksumMismatch,
    Denied,
    ConfirmTimeout,
    ScanTooLarge,
}

impl ErrorCode {
    pub fn code(self) -> u16 {
        match self {
            Self::Success => 0,
            Self::Unknown => 4000,
            Self::Unauthorized => 4001,
            Self::SessionMissing => 4002,
            Self::OffsetMismatch => 4003,
            Self::DiskFull => 4004,
            Self::ChecksumMismatch => 4005,
            Self::Denied => 4006,
            Self::ConfirmTimeout => 4007,
            Self::ScanTooLarge => 4008,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.code() == code)
    }

    pub const ALL: [ErrorCode; 10] = [
        ErrorCode::Success,
        ErrorCode::Unknown,
        ErrorCode::Unauthorized,
        ErrorCode::SessionMissing,
        ErrorCode::OffsetMismatch,
        ErrorCode::DiskFull,
        ErrorCode::ChecksumMismatch,
        ErrorCode::Denied,
        ErrorCode::ConfirmTimeout,
        ErrorCode::ScanTooLarge,
    ];

    /// 默认中文文案（文案不冻结，只有 code 冻结）。
    pub fn message(self) -> &'static str {
        match self {
            Self::Success => "ok",
            Self::Unknown => "未知路由或未分类错误",
            Self::Unauthorized => "token 缺失或不匹配",
            Self::SessionMissing => "会话不存在或已过期",
            Self::OffsetMismatch => "offset 与已收字节不匹配",
            Self::DiskFull => "磁盘空间不足",
            Self::ChecksumMismatch => "sha256 校验失败",
            Self::Denied => "用户拒绝或 PIN 已锁定",
            Self::ConfirmTimeout => "确认超时",
            Self::ScanTooLarge => "扫码直传超出上限",
        }
    }

    /// 仅 4008→413、4000→404 被契约写死，其余按语义选 4xx/5xx。
    pub fn http_status(self) -> u16 {
        match self {
            Self::Success => 200,
            Self::Unknown => 404,
            Self::Unauthorized => 401,
            Self::SessionMissing => 404,
            Self::OffsetMismatch => 409,
            Self::DiskFull => 507,
            Self::ChecksumMismatch => 422,
            Self::Denied => 403,
            Self::ConfirmTimeout => 408,
            Self::ScanTooLarge => 413,
        }
    }
}

/// 响应信封固定 `{code,message,data}`，`data` 为空时显式 `null`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope<T> {
    pub code: u16,
    pub message: String,
    pub data: Option<T>,
}

impl<T> Envelope<T> {
    pub fn success(data: T) -> Self {
        Self {
            code: 0,
            message: ErrorCode::Success.message().to_string(),
            data: Some(data),
        }
    }

    pub fn error(code: ErrorCode) -> Self {
        Self {
            code: code.code(),
            message: code.message().to_string(),
            data: None,
        }
    }

    pub fn is_success(&self) -> bool {
        self.code == 0
    }
}

impl<T: Serialize> Envelope<T> {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            "{\"code\":4000,\"message\":\"序列化失败\",\"data\":null}".to_string()
        })
    }
}

/// 路由/查询参数解析失败 → 4000。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    UnknownRoute(String),
    MissingParam(&'static str),
    BadNumber(&'static str),
    BadToken(&'static str),
}

impl ProtocolError {
    pub fn code(&self) -> ErrorCode {
        ErrorCode::Unknown
    }

    pub fn message(&self) -> String {
        match self {
            Self::UnknownRoute(path) => format!("未知路由 {path}"),
            Self::MissingParam(name) => format!("缺少参数 {name}"),
            Self::BadNumber(name) => format!("参数 {name} 不是合法整数"),
            Self::BadToken(name) => format!("参数 {name} 不是合法 token"),
        }
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ProtocolError {}

/// 请求行：`PUT /api/v1/upload?session=s&file=f&offset=0 HTTP/1.1`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestLine {
    pub method: Method,
    pub route: Route,
    pub query: String,
}

/// 解析请求行；未知路由/方法不匹配一律 `UnknownRoute`（4000）。
pub fn parse_request_line(line: &str) -> Result<RequestLine, ProtocolError> {
    let mut parts = line.split_whitespace();
    let raw_method = parts
        .next()
        .ok_or_else(|| ProtocolError::UnknownRoute(line.to_string()))?;
    let target = parts
        .next()
        .ok_or_else(|| ProtocolError::UnknownRoute(line.to_string()))?;
    let method = Method::parse(raw_method)
        .ok_or_else(|| ProtocolError::UnknownRoute(raw_method.to_string()))?;
    let route = Route::resolve(method, target)
        .ok_or_else(|| ProtocolError::UnknownRoute(target.to_string()))?;
    let query = target
        .split_once('?')
        .map_or("", |(_, query)| query)
        .to_string();
    Ok(RequestLine {
        method,
        route,
        query,
    })
}

/// 百分号解码：`+` → 空格，`%XX` → 字节，非法序列原样保留。
pub fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                match (hex::nibble(bytes[index + 1]), hex::nibble(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// query string → 已解码的键值表（保持原序，重复键保留）。
pub fn parse_query(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (percent_decode(key), percent_decode(value)),
            None => (percent_decode(pair), String::new()),
        })
        .collect()
}

fn query_value(query: &str, key: &str) -> Option<String> {
    parse_query(query)
        .into_iter()
        .find_map(|(name, value)| (name == key).then_some(value))
}

/// `POST /api/v1/offer` 的 5 个报文结构。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferFile {
    pub file_id: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub mime: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferRequest {
    pub sender_device_id: String,
    pub sender_alias: String,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub pin: Option<String>,
    pub files: Vec<OfferFile>,
}

/// `/offer` 决策结果：approved / pending / denied。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OfferState {
    Approved,
    Pending,
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedFile {
    pub file_id: String,
    /// 由接收端 `.part` 实际大小回填。
    pub offset: u64,
}

/// 响应 `data = {sessionId, token, state, accepted[], pairingKey?}`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferReply {
    pub session_id: String,
    #[serde(default)]
    pub token: Option<String>,
    pub state: OfferState,
    #[serde(default)]
    pub accepted: Vec<AcceptedFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing_key: Option<String>,
}

/// `PUT /api/v1/upload` 的 query：`session`、`file`、`offset`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadQuery {
    pub session: String,
    pub file: String,
    pub offset: u64,
}

impl UploadQuery {
    pub fn from_query(query: &str) -> Result<Self, ProtocolError> {
        let session =
            query_value(query, "session").ok_or(ProtocolError::MissingParam("session"))?;
        let file = query_value(query, "file").ok_or(ProtocolError::MissingParam("file"))?;
        let offset = query_value(query, "offset").ok_or(ProtocolError::MissingParam("offset"))?;
        let offset = offset
            .parse::<u64>()
            .map_err(|_| ProtocolError::BadNumber("offset"))?;
        Ok(Self {
            session,
            file,
            offset,
        })
    }
}

/// `POST /api/v1/cancel` 的 query：只有 `session`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CancelQuery {
    pub session: String,
}

impl CancelQuery {
    pub fn from_query(query: &str) -> Result<Self, ProtocolError> {
        Ok(Self {
            session: query_value(query, "session").ok_or(ProtocolError::MissingParam("session"))?,
        })
    }
}

/// `GET /scan?t=` 与 `POST /scan/upload?t=&name=`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanQuery {
    pub token: String,
}

impl ScanQuery {
    pub fn from_query(query: &str) -> Result<Self, ProtocolError> {
        Ok(Self {
            token: query_value(query, "t").ok_or(ProtocolError::MissingParam("t"))?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanUploadQuery {
    pub token: String,
    pub name: String,
}

impl ScanUploadQuery {
    pub fn from_query(query: &str) -> Result<Self, ProtocolError> {
        let token = query_value(query, "t").ok_or(ProtocolError::MissingParam("t"))?;
        let name = query_value(query, "name").unwrap_or_default();
        Ok(Self { token, name })
    }
}

/// `GET /api/v1/info` 的 data：字段与 announce 对齐（契约未给示例，按 §2.2 同名字段）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoReply {
    pub device_id: String,
    pub alias: String,
    pub device_type: String,
    pub port: u16,
    pub proto: String,
    pub caps: Vec<Cap>,
    pub app_version: String,
}

#[cfg(test)]
#[path = "tests/protocol.rs"]
mod tests;
