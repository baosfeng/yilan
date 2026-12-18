//! 链接预览（M16.4 · G6）：URL 白名单 / SSRF 边界 / HTML 元信息解析 / TTL 纯逻辑。
//!
//! 只做解析与判定，不联网；socket / DNS 解析在 desktop 层，并且每个解析结果都要过 `is_public_ip`。

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};
use url::Url;

/// 成功元数据的缓存时间：7 天。
pub const TTL_SECS: f64 = 7.0 * 24.0 * 3600.0;
/// 失败结果的短缓存：1 小时后允许重试（不把失败当永久结论）。
pub const FAILURE_TTL_SECS: f64 = 3600.0;
/// 标题最多保留的 Unicode 标量数。
pub const TITLE_MAX_CHARS: usize = 140;
/// 响应体读取上限（字节）；desktop 读到这里即停。
pub const MAX_BODY_BYTES: usize = 256 * 1024;
/// 抓取总超时（毫秒）。
pub const FETCH_TIMEOUT_MS: u64 = 2000;
/// 最多跟随的重定向跳数。
pub const MAX_REDIRECTS: usize = 3;

/// 页面里解析出的元信息（绝对 URL、已过白名单）。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedPage {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
}

/// 文本是否是「单个可预览的公共 http/https URL」；是则返回规范化后的 URL。
pub fn previewable_url(text: &str) -> Option<String> {
    let value = text.trim();
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?;
    if !is_public_host(host) {
        return None;
    }
    Some(url.to_string())
}

/// host 白名单：只放行公网域名 / 公网 IP 字面量；localhost、内网、保留段一律拒绝。
pub fn is_public_host(host: &str) -> bool {
    let host = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() || host.contains("..") || host.starts_with('.') {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return is_public_ip(ip);
    }
    // 纯数字 / 十六进制主机名：URL 解析会把十进制 IP 归一成 Ipv4，这里再兜一层。
    if host.parse::<u64>().is_ok() {
        return false;
    }
    let blocked = host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".localdomain")
        || host.ends_with(".home.arpa");
    // 单标签主机名（intranet / 容器服务名）没有公网 TLD，直接拒绝。
    !blocked && host.contains('.')
}

/// 解析结果是否允许连接：与 `is_public_host` 同一套 IP 白名单。
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_public_v4(mapped);
            }
            let seg = v6.segments();
            // NAT64 64:ff9b::/96：按内嵌 v4 判定。
            if seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2..6].iter().all(|s| *s == 0) {
                let v4 = Ipv4Addr::new(
                    (seg[6] >> 8) as u8,
                    seg[6] as u8,
                    (seg[7] >> 8) as u8,
                    seg[7] as u8,
                );
                return is_public_v4(v4);
            }
            // 只放行全球单播 2000::/3，再剔除文档 / 基准测试段。
            (seg[0] & 0xe000) == 0x2000
                && !(seg[0] == 0x2001 && seg[1] == 0x0db8)
                && !(seg[0] == 0x2001 && seg[1] == 0x0002)
        }
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let blocked = a == 0
        || a == 10
        || a == 127
        || a >= 224
        || (a == 100 && (b & 0xc0) == 64)
        || (a == 169 && b == 254)
        || (a == 172 && (b & 0xf0) == 16)
        || (a == 192 && b == 0)
        || (a == 192 && b == 168)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113);
    !blocked
}

/// 站点名：host 小写、去尾点、去 `www.` 前缀；拿不到返回 None。
pub fn domain_of(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed
        .host_str()?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let site = host.strip_prefix("www.").unwrap_or(&host);
    Some(site.to_string())
}

/// 缓存是否仍然新鲜：ok 7 天，failed 1 小时；未来时间戳按新鲜处理。
pub fn is_fresh(status: &str, fetched_at: f64, now: f64) -> bool {
    if !fetched_at.is_finite() || fetched_at <= 0.0 {
        return false;
    }
    if now <= fetched_at {
        return true;
    }
    let ttl = if status == "ok" {
        TTL_SECS
    } else {
        FAILURE_TTL_SECS
    };
    now - fetched_at < ttl
}

/// 解析 HTML 元信息：title / og:image / favicon。所有输出 URL 都是公共 http/https 的绝对地址。
pub fn parse_page(html: &str, base_url: &str) -> ParsedPage {
    let Ok(base) = Url::parse(base_url) else {
        return ParsedPage::default();
    };
    if previewable_url(base.as_str()).is_none() {
        return ParsedPage::default();
    }
    let lower = ascii_lower(html);
    let mut og_title: Option<String> = None;
    let mut image: Option<String> = None;
    let mut twitter_image: Option<String> = None;
    let mut twitter_title: Option<String> = None;
    let mut rel_icon: Option<String> = None;
    let mut pos = 0usize;
    while let Some(found) = find_from(&lower, b"<", pos) {
        let rest = &lower[found + 1..];
        if rest.starts_with(b"meta") && boundary(&rest[4..]) {
            let Some(end) = tag_end(html, found + 1) else {
                break;
            };
            let attrs = parse_attrs(&html[found + 5..end]);
            let key = attr(&attrs, "property")
                .or_else(|| attr(&attrs, "name"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let content = attr(&attrs, "content").unwrap_or_default();
            if content.trim().is_empty() {
                pos = end + 1;
                continue;
            }
            match key.as_str() {
                "og:title" if og_title.is_none() => og_title = Some(content),
                "twitter:title" if twitter_title.is_none() => twitter_title = Some(content),
                "og:image" | "og:image:url" | "og:image:secure_url" if image.is_none() => {
                    image = Some(content)
                }
                "twitter:image" | "twitter:image:src" if twitter_image.is_none() => {
                    twitter_image = Some(content)
                }
                _ => {}
            }
            pos = end + 1;
        } else if rest.starts_with(b"link") && boundary(&rest[4..]) {
            let Some(end) = tag_end(html, found + 1) else {
                break;
            };
            let attrs = parse_attrs(&html[found + 5..end]);
            let rel = attr(&attrs, "rel").unwrap_or_default().to_ascii_lowercase();
            let is_icon = rel.split_whitespace().any(|part| part == "icon")
                || rel == "apple-touch-icon"
                || rel == "apple-touch-icon-precomposed";
            if is_icon {
                if let Some(href) = attr(&attrs, "href") {
                    rel_icon.get_or_insert(href);
                }
            }
            pos = end + 1;
        } else {
            pos = found + 1;
        }
    }
    let title = extract_title(html, &lower).or_else(|| {
        og_title
            .and_then(|value| clean_text(&value))
            .or_else(|| twitter_title.and_then(|value| clean_text(&value)))
    });
    let image = image
        .or(twitter_image)
        .and_then(|value| resolve_public(&base, &value));
    let icon = rel_icon
        .and_then(|value| resolve_public(&base, &value))
        .or_else(|| default_icon(&base));
    ParsedPage { title, image, icon }
}

/// HTML 实体解码：命名实体（常见子集）+ 十进制 / 十六进制数字实体；未知实体原样保留。
pub fn decode_entities(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'&' {
            let ch = input[index..].chars().next().unwrap_or(' ');
            out.push(ch);
            index += ch.len_utf8();
            continue;
        }
        let Some(rel) = input[index + 1..].find(';') else {
            out.push('&');
            index += 1;
            continue;
        };
        if rel > 10 {
            out.push('&');
            index += 1;
            continue;
        }
        let entity = &input[index + 1..index + 1 + rel];
        let decoded = decode_one(entity);
        match decoded {
            Some(text) => {
                out.push_str(&text);
                index += rel + 2;
            }
            None => {
                out.push('&');
                index += 1;
            }
        }
    }
    out
}

fn decode_one(entity: &str) -> Option<String> {
    if let Some(rest) = entity.strip_prefix('#') {
        let code = if let Some(hex) = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            rest.parse::<u32>().ok()?
        };
        return char::from_u32(code).map(|ch| ch.to_string());
    }
    let matched = match entity.to_ascii_lowercase().as_str() {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "rsquo" => "’",
        "lsquo" => "‘",
        "rdquo" => "”",
        "ldquo" => "“",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        _ => return None,
    };
    Some(matched.to_string())
}

fn extract_title(html: &str, lower: &[u8]) -> Option<String> {
    let start = find_from(lower, b"<title", 0)?;
    let after = lower.get(start + 6)?;
    if !(after.is_ascii_whitespace() || *after == b'>') {
        return None;
    }
    let open_end = tag_end(html, start + 1)?;
    let close = find_from(lower, b"</title", open_end + 1)?;
    clean_text(&html[open_end + 1..close])
}

fn clean_text(raw: &str) -> Option<String> {
    let decoded = decode_entities(&strip_tags(raw));
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out: String = trimmed.chars().take(TITLE_MAX_CHARS).collect();
    if trimmed.chars().count() > TITLE_MAX_CHARS {
        out.push('…');
    }
    Some(out)
}

fn strip_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn resolve_public(base: &Url, raw: &str) -> Option<String> {
    let raw = decode_entities(raw.trim());
    if raw.is_empty() || raw.starts_with("data:") || raw.starts_with("javascript:") {
        return None;
    }
    let joined = base.join(&raw).ok()?;
    previewable_url(joined.as_str())
}

fn default_icon(base: &Url) -> Option<String> {
    let origin = base.origin().ascii_serialization();
    previewable_url(&format!("{origin}/favicon.ico"))
}

fn ascii_lower(text: &str) -> Vec<u8> {
    text.bytes().map(|byte| byte.to_ascii_lowercase()).collect()
}

fn find_from(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= haystack.len() || needle.is_empty() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| offset + from)
}

fn boundary(rest: &[u8]) -> bool {
    rest.first()
        .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/')
}

/// 标签结束的 `>` 位置（尊重引号内的 `>`）。
fn tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(q) if byte == q => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(index),
            None => {}
        }
        index += 1;
    }
    None
}

/// 解析标签属性：name / content / property / rel / href；属性顺序与引号风格任意。
fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let bytes = raw.as_bytes();
    let mut attrs = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'>'
        {
            index += 1;
        }
        if name_start == index {
            index += 1;
            continue;
        }
        let name = raw[name_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            attrs.push((name, String::new()));
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let value = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let quote = bytes[index];
            index += 1;
            let start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let value = raw[start..index].to_string();
            index = (index + 1).min(bytes.len());
            value
        } else {
            let start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>'
            {
                index += 1;
            }
            raw[start..index].to_string()
        };
        attrs.push((name, value));
    }
    attrs
}

fn attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_single_public_http_url_is_previewable() {
        assert_eq!(
            previewable_url(" https://example.com/news?id=1 ").as_deref(),
            Some("https://example.com/news?id=1")
        );
        assert!(previewable_url("http://example.com").is_some());
        assert!(previewable_url("https://example.com and more").is_none());
        assert!(previewable_url("file:///etc/passwd").is_none());
        assert!(previewable_url("ftp://example.com/x").is_none());
        assert!(previewable_url("javascript:alert(1)").is_none());
        assert!(previewable_url("https://user:pass@example.com/").is_none());
        assert!(previewable_url("not a url").is_none());
    }

    #[test]
    fn ssrf_private_hosts_are_rejected() {
        for bad in [
            "localhost",
            "foo.localhost",
            "printer.local",
            "service.internal",
            "intranet",
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "::1",
            "::",
            "fc00::1",
            "fe80::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
        ] {
            assert!(!is_public_host(bad), "应拒绝 {bad}");
        }
        for good in [
            "example.com",
            "sub.example.co.uk",
            "8.8.8.8",
            "2606:4700:4700::1111",
        ] {
            assert!(is_public_host(good), "应放行 {good}");
        }
        for bad in [
            "http://127.0.0.1:8080/x",
            "http://localhost/",
            "http://[::1]/",
            "http://169.254.169.254/latest/meta-data",
            "http://192.168.0.1/",
            "https://foo.local/a",
        ] {
            assert!(previewable_url(bad).is_none(), "应拒绝 {bad}");
        }
        // 十进制 IP：url crate 会归一成 127.0.0.1，同样要拒绝。
        assert!(previewable_url("http://2130706433/").is_none());
    }

    #[test]
    fn domain_drops_www_and_suffix_dot() {
        assert_eq!(
            domain_of("https://www.example.com/a").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            domain_of("https://EXAMPLE.com./a").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            domain_of("https://blog.example.com/a").as_deref(),
            Some("blog.example.com")
        );
        assert_eq!(domain_of("not a url"), None);
    }

    #[test]
    fn cache_ttl_is_seven_days_and_failure_one_hour() {
        let now = 1_000_000.0;
        assert!(is_fresh("ok", now - 60.0, now));
        assert!(is_fresh("ok", now - TTL_SECS + 1.0, now));
        assert!(!is_fresh("ok", now - TTL_SECS, now));
        assert!(is_fresh("failed", now - 59.0, now));
        assert!(!is_fresh("failed", now - FAILURE_TTL_SECS, now));
        assert!(!is_fresh("ok", 0.0, now));
        assert!(is_fresh("ok", now + 10.0, now));
    }

    #[test]
    fn parses_title_image_icon_and_entities() {
        let html = r#"<!doctype html><html><head>
            <title> Tom &amp; Jerry &#39;s  &lt;Guide&gt; </title>
            <meta content="https://cdn.example.com/card.png" property="og:image">
            <link href="/static/favicon.png" rel="shortcut icon">
            </head><body><title>inner ignored</title></body></html>"#;
        let page = parse_page(html, "https://example.com/post/1");
        assert_eq!(page.title.as_deref(), Some("Tom & Jerry 's <Guide>"));
        assert_eq!(
            page.image.as_deref(),
            Some("https://cdn.example.com/card.png")
        );
        assert_eq!(
            page.icon.as_deref(),
            Some("https://example.com/static/favicon.png")
        );
    }

    #[test]
    fn falls_back_to_og_title_twitter_image_and_favicon() {
        let html = r#"<html><head>
            <meta name='og:title' content='OG &quot;Title&quot;'>
            <meta name="twitter:image" content="//img.example.com/a.png">
            </head></html>"#;
        let page = parse_page(html, "https://www.example.com/a/b");
        assert_eq!(page.title.as_deref(), Some("OG \"Title\""));
        assert_eq!(page.image.as_deref(), Some("https://img.example.com/a.png"));
        assert_eq!(
            page.icon.as_deref(),
            Some("https://www.example.com/favicon.ico")
        );
    }

    #[test]
    fn rejects_private_and_relative_bad_metadata_urls() {
        let html = r#"<title>t</title>
            <meta property="og:image" content="http://127.0.0.1/x.png">
            <link rel="icon" href="javascript:alert(1)">"#;
        let page = parse_page(html, "https://example.com/");
        assert_eq!(page.image, None);
        assert_eq!(
            page.icon.as_deref(),
            Some("https://example.com/favicon.ico")
        );
        // 非公共 base 不解析任何东西。
        let bad = parse_page(html, "http://127.0.0.1/");
        assert_eq!(bad, ParsedPage::default());
    }

    #[test]
    fn decodes_numeric_entities_and_keeps_unknown() {
        assert_eq!(
            decode_entities("a&#39;b&#x27;c&amp;d&unknown;e"),
            "a'b'c&d&unknown;e"
        );
        assert_eq!(decode_entities("plain & text"), "plain & text");
    }

    #[test]
    fn long_title_is_truncated_on_char_boundary() {
        let title = "中".repeat(200);
        let page = parse_page(&format!("<title>{title}</title>"), "https://example.com/");
        let got = page.title.unwrap();
        assert_eq!(got.chars().count(), TITLE_MAX_CHARS + 1);
        assert!(got.ends_with('…'));
    }
}
