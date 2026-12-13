//! 最小 base64 编解码：整屏背景图以 data URL 过 IPC，前端回传的合成 PNG 也走这里。
//!
//! 不引新依赖：Cargo.toml 不在本轮可改范围，且只需要标准字母表 + 补位。

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 标准 base64（带 `=` 补位）。
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or_default());
        let b2 = u32::from(chunk.get(2).copied().unwrap_or_default());
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// 解码：容忍 `data:...;base64,` 前缀、换行与空白；非法字符直接报错（不静默丢字节）。
pub fn decode(text: &str) -> Result<Vec<u8>, String> {
    let trimmed = text.trim();
    let raw = if trimmed.starts_with("data:") {
        trimmed
            .split_once(',')
            .map(|(_, payload)| payload)
            .unwrap_or("")
    } else {
        trimmed
    };
    let mut buffer = [0u8; 4];
    let mut filled = 0;
    let mut out = Vec::with_capacity(raw.len() / 4 * 3);
    for ch in raw.chars() {
        let value = match ch {
            'A'..='Z' => ch as u8 - b'A',
            'a'..='z' => ch as u8 - b'a' + 26,
            '0'..='9' => ch as u8 - b'0' + 52,
            '+' => 62,
            '/' => 63,
            '=' => 64,
            other if other.is_whitespace() => continue,
            other => return Err(format!("base64 非法字符：{other:?}")),
        };
        buffer[filled] = value;
        filled += 1;
        if filled < 4 {
            continue;
        }
        out.push((buffer[0] << 2) | (buffer[1] >> 4));
        if buffer[2] != 64 {
            out.push((buffer[1] << 4) | (buffer[2] >> 2));
            if buffer[3] != 64 {
                out.push((buffer[2] << 6) | buffer[3]);
            }
        }
        filled = 0;
    }
    match filled {
        0 => Ok(out),
        // 未补位的尾部：按已有位补 0 继续解（前端一般会补位）。
        2 => {
            out.push(buffer[0] << 2 | buffer[1] >> 4);
            Ok(out)
        }
        3 => {
            out.push(buffer[0] << 2 | buffer[1] >> 4);
            out.push(buffer[1] << 4 | buffer[2] >> 2);
            Ok(out)
        }
        _ => Err("base64 尾部不完整".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_known_vectors() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"f"), "Zg==");
        assert_eq!(encode(b"fo"), "Zm8=");
        assert_eq!(encode(b"foo"), "Zm9v");
        assert_eq!(encode(b"foob"), "Zm9vYg==");
        assert_eq!(encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn decodes_known_vectors() {
        assert_eq!(decode("").unwrap(), b"");
        assert_eq!(decode("Zg==").unwrap(), b"f");
        assert_eq!(decode("Zm9vYmFy").unwrap(), b"foobar");
    }

    #[test]
    fn round_trips_binary_and_strips_data_url() {
        let bytes: Vec<u8> = (0u8..=255).collect();
        let encoded = encode(&bytes);
        assert_eq!(decode(&encoded).unwrap(), bytes);
        let wrapped = format!("data:image/png;base64,{encoded}");
        assert_eq!(decode(&wrapped).unwrap(), bytes);
        // 换行容忍（webview 有时会折行）
        let folded = format!(
            "{}\n{}",
            &encoded[..8.min(encoded.len())],
            &encoded[8.min(encoded.len())..]
        );
        assert_eq!(decode(&folded).unwrap(), bytes);
    }

    #[test]
    fn rejects_illegal_characters() {
        assert!(decode("Zm9v*").is_err());
        assert!(decode("中").is_err());
    }
}
