//! 更新检查的纯逻辑：版本号解析比较与 GitHub Release 响应解析。
//!
//! 网络请求在桌面端 `update` 命令层；这里只放可单测断言的口径。
//! 版本号规则：去 `v`/`V` 前缀、允许 1–3 段主版本（缺段补 0）、忽略 `+build`、
//! 预发布（`-rc.1`）按 SemVer 2.0 比较且低于同版本正式版。

use std::cmp::Ordering;

use serde::Serialize;

/// 更新源（GitHub Releases）返回的一条正式发布。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    /// 规范化版本号（去掉前缀 v），如 `0.5.0`。
    pub version: String,
    /// 原始 tag，如 `v0.5.0`。
    pub tag: String,
    /// 发布页地址（只接受 `https://github.com/`）。
    pub url: String,
    /// ISO 8601 发布时间；缺失为空串。
    pub published_at: String,
    /// 发布说明正文（去首尾空白）；缺失为空串。
    pub notes: String,
}

/// 一次检查的结果：当前版本 + 最新发布（没有已发布版本时为 None）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub current: String,
    pub latest: Option<ReleaseInfo>,
    pub available: bool,
}

/// 规范化版本串：去首尾空白与一个 `v`/`V` 前缀，主版本补齐为三段，丢弃 `+build`。
/// 非法输入返回 None（不猜测、不把它当 0）。
pub fn normalize_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let trimmed = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let (without_build, _) = trimmed.split_once('+').unwrap_or((trimmed, ""));
    let (core, pre) = without_build
        .split_once('-')
        .map_or((without_build, None), |(core, pre)| (core, Some(pre)));
    if core.is_empty() {
        return None;
    }
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() > 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let mut numbers = [0u64; 3];
    for (index, part) in parts.iter().enumerate() {
        numbers[index] = part.parse().ok()?;
    }
    let mut normalized = format!("{}.{}.{}", numbers[0], numbers[1], numbers[2]);
    if let Some(pre) = pre {
        let valid = !pre.is_empty()
            && pre.split('.').all(|id| {
                !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !valid {
            return None;
        }
        normalized.push('-');
        normalized.push_str(pre);
    }
    Some(normalized)
}

/// 比较两个版本号；任意一方无法识别时返回 None。
pub fn compare_versions(left: &str, right: &str) -> Option<Ordering> {
    let left = normalize_version(left)?;
    let right = normalize_version(right)?;
    let (left_core, left_pre) = split_normalized(&left);
    let (right_core, right_pre) = split_normalized(&right);
    let core = left_core.cmp(&right_core);
    if core != Ordering::Equal {
        return Some(core);
    }
    Some(compare_prerelease(left_pre, right_pre))
}

/// `latest` 是否严格新于 `current`；任一非法版本一律返回 false（不误报有更新）。
pub fn is_newer(current: &str, latest: &str) -> bool {
    compare_versions(latest, current) == Some(Ordering::Greater)
}

/// 组装检查结果：只有最新版严格新于当前版本才算有更新。
pub fn evaluate_update(current: &str, latest: Option<ReleaseInfo>) -> UpdateCheck {
    let available = latest
        .as_ref()
        .is_some_and(|release| is_newer(current, &release.version));
    UpdateCheck {
        current: current.to_string(),
        latest,
        available,
    }
}

/// 解析 GitHub `/releases/latest` 响应。草稿 / 预发布、缺字段、非 GitHub 发布页一律拒绝。
pub fn parse_release(body: &serde_json::Value) -> Result<ReleaseInfo, String> {
    let flag = |key: &str| {
        body.get(key)
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    };
    if flag("draft") || flag("prerelease") {
        return Err("更新源返回的是草稿或预发布版本".to_string());
    }
    let tag = body
        .get("tag_name")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| "更新源响应缺少 tag_name".to_string())?;
    let version = normalize_version(tag).ok_or_else(|| format!("无法识别的版本号：{tag}"))?;
    let url = body
        .get("html_url")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or("");
    if !is_github_release_url(url) {
        return Err(format!("更新源发布地址不可信：{url}"));
    }
    let text = |key: &str| body.get(key).and_then(|value| value.as_str()).unwrap_or("");
    Ok(ReleaseInfo {
        version,
        tag: tag.to_string(),
        url: url.to_string(),
        published_at: text("published_at").trim().to_string(),
        notes: text("body").trim().to_string(),
    })
}

/// 发布页只接受 GitHub 的 HTTPS 地址，且不能夹带空白（防止把别处链接显示成更新下载）。
fn is_github_release_url(url: &str) -> bool {
    url.starts_with("https://github.com/") && !url.chars().any(char::is_whitespace)
}

fn split_normalized(version: &str) -> ([u64; 3], Option<&str>) {
    let (core, pre) = version
        .split_once('-')
        .map_or((version, None), |(core, pre)| (core, Some(pre)));
    let mut parts = core.split('.').map(|part| part.parse::<u64>().unwrap_or(0));
    let core = [
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    ];
    (core, pre)
}

/// 预发布比较：无预发布 > 有预发布；逐段数字按数值、数字 < 非数字、非数字按字典序；短者小。
fn compare_prerelease(left: Option<&str>, right: Option<&str>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => {
            for (a, b) in left.split('.').zip(right.split('.')) {
                let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => a.cmp(b),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            left.split('.').count().cmp(&right.split('.').count())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(version: &str) -> ReleaseInfo {
        ReleaseInfo {
            version: version.to_string(),
            tag: format!("v{version}"),
            url: "https://github.com/baosfeng/yilan/releases/tag/v0.5.0".to_string(),
            published_at: "2026-12-24T00:00:00Z".to_string(),
            notes: String::new(),
        }
    }

    #[test]
    fn normalize_accepts_common_forms_and_rejects_garbage() {
        assert_eq!(normalize_version("v0.5.0").as_deref(), Some("0.5.0"));
        assert_eq!(normalize_version(" 0.4.2 ").as_deref(), Some("0.4.2"));
        assert_eq!(normalize_version("0.5").as_deref(), Some("0.5.0"));
        assert_eq!(normalize_version("1").as_deref(), Some("1.0.0"));
        assert_eq!(
            normalize_version("v1.2.3-rc.1+build.9").as_deref(),
            Some("1.2.3-rc.1")
        );
        assert_eq!(normalize_version("1.2.3+build").as_deref(), Some("1.2.3"));
        for bad in [
            "",
            "v",
            "V",
            "1.2.3.4",
            "abc",
            "1..2",
            "1.2.",
            "1.2.3-",
            "1.2.3-rc..1",
            "vv1.0.0",
        ] {
            assert_eq!(normalize_version(bad), None, "{bad} 应被拒绝");
        }
    }

    #[test]
    fn compares_numeric_core_and_build_metadata() {
        assert_eq!(compare_versions("0.4.2", "0.5.0"), Some(Ordering::Less));
        assert_eq!(compare_versions("v0.4.2", "0.4.2"), Some(Ordering::Equal));
        assert_eq!(compare_versions("0.5", "0.5.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("1.10.0", "1.9.9"), Some(Ordering::Greater));
        assert_eq!(
            compare_versions("1.2.3+build.1", "1.2.3"),
            Some(Ordering::Equal)
        );
        assert_eq!(compare_versions("not-a-version", "1.0.0"), None);
    }

    #[test]
    fn prerelease_orders_below_stable_and_uses_semver_rules() {
        assert_eq!(
            compare_versions("0.5.0-rc.1", "0.5.0"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("0.5.0-beta", "0.5.0-rc"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("0.5.0-rc.2", "0.5.0-rc.10"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("0.5.0-1", "0.5.0-alpha"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("0.5.0-rc", "0.5.0-rc.1"),
            Some(Ordering::Less)
        );
    }

    #[test]
    fn only_strictly_newer_stable_release_is_available() {
        assert!(is_newer("0.4.2", "v0.5.0"));
        assert!(!is_newer("0.5.0", "v0.5.0"));
        assert!(!is_newer("0.4.2", "0.4.2-rc.1"));
        assert!(!is_newer("0.4.2", "garbage"));
        assert!(!is_newer("garbage", "0.5.0"));
        assert!(evaluate_update("0.4.2", Some(release("0.5.0"))).available);
        assert!(!evaluate_update("0.5.0", Some(release("0.5.0"))).available);
        let none = evaluate_update("0.4.2", None);
        assert!(!none.available);
        assert_eq!(none.latest, None);
    }

    #[test]
    fn parses_github_release_payload() {
        let body = json!({
            "tag_name": " v0.5.0 ",
            "html_url": "https://github.com/baosfeng/yilan/releases/tag/v0.5.0",
            "published_at": "2026-12-24T00:00:00Z",
            "body": "\n## 更新\n- 更新检查\n",
            "draft": false,
            "prerelease": false
        });
        let parsed = parse_release(&body).unwrap();
        assert_eq!(parsed.version, "0.5.0");
        assert_eq!(parsed.tag, "v0.5.0");
        assert_eq!(parsed.published_at, "2026-12-24T00:00:00Z");
        assert_eq!(parsed.notes, "## 更新\n- 更新检查");
    }

    #[test]
    fn rejects_draft_prerelease_missing_fields_and_untrusted_urls() {
        let base = |patch: serde_json::Value| {
            let mut body = json!({
                "tag_name": "v0.5.0",
                "html_url": "https://github.com/baosfeng/yilan/releases/tag/v0.5.0"
            });
            for (key, value) in patch.as_object().unwrap() {
                body[key] = value.clone();
            }
            body
        };
        assert!(parse_release(&base(json!({ "draft": true })))
            .unwrap_err()
            .contains("草稿"));
        assert!(parse_release(&base(json!({ "prerelease": true })))
            .unwrap_err()
            .contains("预发布"));
        assert!(
            parse_release(&json!({ "html_url": "https://github.com/a/b" }))
                .unwrap_err()
                .contains("tag_name")
        );
        assert!(parse_release(&base(json!({ "tag_name": "nightly" })))
            .unwrap_err()
            .contains("版本号"));
        for url in [
            "http://github.com/a/b",
            "https://evil.example/github.com/a",
            "https://github.com/a/b extra",
            "",
        ] {
            assert!(
                parse_release(&base(json!({ "html_url": url })))
                    .unwrap_err()
                    .contains("不可信"),
                "{url} 应被拒绝"
            );
        }
        let missing_optional = parse_release(&base(json!({}))).unwrap();
        assert_eq!(missing_optional.published_at, "");
        assert_eq!(missing_optional.notes, "");
    }
}
