//! 十六进制编解码：pairingKey（32 字节 ↔ 64 hex）与扫码 token（16 字节 ↔ 32 hex）共用。
//!
//! 纯函数，输入非法返回 `None`，不 panic、不做宽松截断。

/// 一位十六进制字符 → 0..=15。
pub fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// 字节转小写 hex。
pub fn encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

/// hex → 字节；长度为奇数或含非法字符返回 `None`（大小写都收）。
pub fn decode(raw: &str) -> Option<Vec<u8>> {
    let bytes = raw.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        out.push(nibble(pair[0])? * 16 + nibble(pair[1])?);
    }
    Some(out)
}

/// 定长 hex → 定长字节数组；长度不符返回 `None`。
pub fn decode_fixed<const N: usize>(raw: &str) -> Option<[u8; N]> {
    let bytes = decode(raw)?;
    bytes.try_into().ok()
}

/// 是否合法 hex（长度由调用方另判）。
pub fn is_hex(raw: &str) -> bool {
    !raw.is_empty() && raw.bytes().all(|byte| nibble(byte).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_is_lowercase() {
        let raw = [0x00_u8, 0x0f, 0xa5, 0xff];
        assert_eq!(encode(&raw), "000fa5ff");
        assert_eq!(decode(&encode(&raw)).unwrap(), raw.to_vec());
    }

    #[test]
    fn decode_rejects_bad_input() {
        assert_eq!(decode("abc"), None);
        assert_eq!(decode("zz"), None);
        assert_eq!(decode_fixed::<2>("00ff00"), None);
        assert!(is_hex("DEADBEEF"));
        assert!(!is_hex("dead beef"));
    }
}
