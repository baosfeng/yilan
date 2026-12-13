//! `/24` 单播兜底：由本机 IP + 掩码推出候选地址，最多 254 个，排除自身与 .0/.255。
//!
//! 契约 §2.2 冻结兜底顺序：组播 → 广播 → `/24` 逐 IP 单播（并发 128、单批 300ms）。

use std::collections::BTreeSet;
use std::net::Ipv4Addr;

/// 单批并发数 128。
pub const SCAN_BATCH_SIZE: usize = 128;
/// 本期兜底只做 /24。
pub const SUPPORTED_PREFIX: u8 = 24;

/// 解析本机 IP（非法或 IPv6 返回 `None`）。
pub fn parse_local(raw: &str) -> Option<Ipv4Addr> {
    raw.trim().parse::<Ipv4Addr>().ok()
}

/// 字符串入口：非法 IP 或非 /24 掩码 → 空数组（不 panic）。
pub fn candidates_from_str(local: &str, prefix_len: u8) -> Vec<Ipv4Addr> {
    match parse_local(local) {
        Some(address) => candidates(address, prefix_len),
        None => Vec::new(),
    }
}

/// `/24` 候选：同前三段的 1…254，去掉自身、网络号 `.0` 与广播 `.255`。
pub fn candidates(local: Ipv4Addr, prefix_len: u8) -> Vec<Ipv4Addr> {
    if prefix_len != SUPPORTED_PREFIX {
        return Vec::new();
    }
    let octets = local.octets();
    let self_last = octets[3];
    let mut out = Vec::with_capacity(254);
    for last in 1..=254_u8 {
        if last == self_last {
            continue;
        }
        out.push(Ipv4Addr::new(octets[0], octets[1], octets[2], last));
    }
    out
}

/// 去重后的候选（防御同 IP 多次上报）。
pub fn unique_candidates(local: Ipv4Addr, prefix_len: u8) -> Vec<Ipv4Addr> {
    let set: BTreeSet<Ipv4Addr> = candidates(local, prefix_len).into_iter().collect();
    set.into_iter().collect()
}

/// 按 128 分批；空输入 → 空批。
pub fn batches(ips: &[Ipv4Addr]) -> Vec<&[Ipv4Addr]> {
    batches_with(ips, SCAN_BATCH_SIZE)
}

/// 指定批大小分批；`size == 0` 退回默认 128。
pub fn batches_with(ips: &[Ipv4Addr], size: usize) -> Vec<&[Ipv4Addr]> {
    if ips.is_empty() {
        return Vec::new();
    }
    let size = if size == 0 { SCAN_BATCH_SIZE } else { size };
    ips.chunks(size).collect()
}

#[cfg(test)]
#[path = "tests/subnet.rs"]
mod tests;
