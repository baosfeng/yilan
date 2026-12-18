//! 16 家额度 provider：DTO + 纯函数解码 + HTTP / 本机 CLI 装配（契约 `docs/12-M5契约.md` +
//! `docs/m13-billing/01-契约.md` + `docs/m16/m164-quota-providers.md`）。
//!
//! 边界：本 crate 只负责「拿响应 → 解成统一模型」，不含调度、存储、UI；
//! `decode_*` 全部是纯函数，单测用自造 fixture，不联网。

pub mod decode;
pub mod error;
pub mod fetcher;
pub mod http;
pub mod kinds;
pub mod providers;
pub mod proxy;

pub use decode::{
    Decoded, RelativeReset, Usage, UsageBucket, UsageGroup, UsageMetrics, UsageRange,
};
pub use error::{BillingError, DecodeError, ErrorKind};
pub use fetcher::{now_ms, FetchRequest, Fetcher};
pub use kinds::{spec, KindSpec, KINDS};
pub use proxy::ProxySpec;

/// 离线解码入口（测试 / 调试 / 缓存回放用）。
pub fn decode_body(kind: &str, body: &str) -> Result<Decoded, BillingError> {
    providers::decode(kind, body).map_err(BillingError::from)
}
