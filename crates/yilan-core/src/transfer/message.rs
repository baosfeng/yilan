//! 发现报文：announce / discover / offer 的编解码与版本兼容。
//!
//! 冻结口径（契约 §2.2）：`v` 必须落在 `1..=1`，更高版本整条忽略；未知字段忽略；
//! 只有 `type` 非法才判无效——其余字段缺失/类型不对时取默认值，不整条丢弃。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// 发现协议版本，当前 1。
pub const PROTOCOL_VERSION: u8 = 1;
/// 启动连发 3 次 ×500ms，之后 5s 心跳。
pub const ANNOUNCE_BURST: u8 = 3;
pub const ANNOUNCE_BURST_GAP_MS: i64 = 500;
pub const HEARTBEAT_MS: i64 = 5_000;
/// 同源 IP 应答 discover 冷却 2s。
pub const DISCOVER_REPLY_COOLDOWN_MS: i64 = 2_000;

/// 报文类型：`announce`（周期）/ `discover`（可只带 v,type）/ `offer`（单播应答）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiscoveryKind {
    Announce,
    Discover,
    Offer,
}

impl DiscoveryKind {
    pub const ALL: [DiscoveryKind; 3] = [Self::Announce, Self::Discover, Self::Offer];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Announce => "announce",
            Self::Discover => "discover",
            Self::Offer => "offer",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

/// 能力位：`send` / `recv`；未知能力值在解码时忽略，不影响整条报文。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cap {
    Send,
    Recv,
}

impl Cap {
    pub const ALL: [Cap; 2] = [Self::Send, Self::Recv];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Send => "send",
            Self::Recv => "recv",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|cap| cap.as_str() == raw)
    }
}

/// 一条发现报文。`discover` 允许只带 `v` + `type`，其余字段为默认值。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryMessage {
    pub v: u8,
    #[serde(rename = "type")]
    pub kind: DiscoveryKind,
    pub device_id: String,
    pub alias: String,
    pub device_type: String,
    pub port: u16,
    pub proto: String,
    pub caps: Vec<Cap>,
    pub app_version: String,
    pub ts: i64,
}

impl Default for DiscoveryMessage {
    fn default() -> Self {
        Self {
            v: PROTOCOL_VERSION,
            kind: DiscoveryKind::Discover,
            device_id: String::new(),
            alias: String::new(),
            device_type: String::new(),
            port: 0,
            proto: "http".to_string(),
            caps: Vec::new(),
            app_version: String::new(),
            ts: 0,
        }
    }
}

impl DiscoveryMessage {
    /// 周期公告：字段顺序与契约 §2.2 示例一致。
    #[allow(clippy::too_many_arguments)]
    pub fn announce(
        device_id: impl Into<String>,
        alias: impl Into<String>,
        device_type: impl Into<String>,
        port: u16,
        caps: Vec<Cap>,
        app_version: impl Into<String>,
        ts: i64,
    ) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            kind: DiscoveryKind::Announce,
            device_id: device_id.into(),
            alias: alias.into(),
            device_type: device_type.into(),
            port,
            proto: "http".to_string(),
            caps,
            app_version: app_version.into(),
            ts,
        }
    }

    /// 最小 discover：只有版本与类型。
    pub fn discover() -> Self {
        Self {
            kind: DiscoveryKind::Discover,
            ..Self::default()
        }
    }

    pub fn is_minimal_discover(&self) -> bool {
        self.kind == DiscoveryKind::Discover && self.device_id.is_empty() && self.port == 0
    }

    /// 编码为 JSON 文本；字段名 camelCase，`type` 单列。
    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// 解码失败原因：版本、类型缺失/非法、JSON 本身损坏。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageError {
    Malformed(String),
    NotObject,
    MissingVersion,
    UnsupportedVersion(u16),
    MissingKind,
    InvalidKind(String),
}

impl MessageError {
    pub fn message(&self) -> String {
        match self {
            Self::Malformed(detail) => format!("报文不是合法 JSON：{detail}"),
            Self::NotObject => "报文不是 JSON 对象".to_string(),
            Self::MissingVersion => "缺少 v".to_string(),
            Self::UnsupportedVersion(version) => format!("不支持的协议版本 {version}"),
            Self::MissingKind => "缺少 type".to_string(),
            Self::InvalidKind(kind) => format!("非法的 type {kind}"),
        }
    }
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for MessageError {}

/// 解码：版本与类型严格，其余字段宽松。
pub fn decode(bytes: &[u8]) -> Result<DiscoveryMessage, MessageError> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|err| MessageError::Malformed(err.to_string()))?;
    let object = value.as_object().ok_or(MessageError::NotObject)?;
    let v = object
        .get("v")
        .and_then(Value::as_u64)
        .ok_or(MessageError::MissingVersion)?;
    if v == 0 || v > u64::from(PROTOCOL_VERSION) {
        return Err(MessageError::UnsupportedVersion(
            u16::try_from(v).unwrap_or(u16::MAX),
        ));
    }
    let raw_kind = object
        .get("type")
        .and_then(Value::as_str)
        .ok_or(MessageError::MissingKind)?;
    let kind = DiscoveryKind::parse(raw_kind)
        .ok_or_else(|| MessageError::InvalidKind(raw_kind.to_string()))?;
    Ok(DiscoveryMessage {
        v: v as u8,
        kind,
        device_id: string_field(object, "deviceId"),
        alias: string_field(object, "alias"),
        device_type: string_field(object, "deviceType"),
        port: u16_field(object, "port"),
        proto: {
            let proto = string_field(object, "proto");
            if proto.is_empty() {
                "http".to_string()
            } else {
                proto
            }
        },
        caps: caps_field(object),
        app_version: string_field(object, "appVersion"),
        ts: i64_field(object, "ts"),
    })
}

fn string_field(object: &Map<String, Value>, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn u16_field(object: &Map<String, Value>, key: &str) -> u16 {
    object
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .unwrap_or_default()
}

fn i64_field(object: &Map<String, Value>, key: &str) -> i64 {
    object.get(key).and_then(Value::as_i64).unwrap_or_default()
}

fn caps_field(object: &Map<String, Value>) -> Vec<Cap> {
    object
        .get("caps")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter_map(Cap::parse)
                .collect()
        })
        .unwrap_or_default()
}

/// 同源 IP 应答 discover 的冷却：上一条应答距今不足 2s 则不再应答。
pub fn reply_allowed(last_reply_ms: Option<i64>, now_ms: i64) -> bool {
    match last_reply_ms {
        Some(last) => now_ms.saturating_sub(last) >= DISCOVER_REPLY_COOLDOWN_MS,
        None => true,
    }
}

#[cfg(test)]
#[path = "tests/message.rs"]
mod tests;
