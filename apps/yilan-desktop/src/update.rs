//! 更新检查命令：向 GitHub Releases 查询最新正式发布，与当前版本比较。
//!
//! 边界：只检查并引导到发布页下载，不下载 / 覆盖安装（当前没有签名与公证密钥，
//! 自动安装不可靠；`update.autoInstall` 键保留但本命令不消费）。

use std::time::Duration;

use yilan_core::update::{evaluate_update, parse_release, UpdateCheck};

const RELEASES_LATEST: &str = "https://api.github.com/repos/baosfeng/yilan/releases/latest";
const TIMEOUT: Duration = Duration::from_secs(8);

#[tauri::command]
pub async fn update_check() -> Result<UpdateCheck, String> {
    let current = env!("CARGO_PKG_VERSION");
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(format!("Yilan/{current}"))
        .build()
        .map_err(|error| format!("创建更新检查客户端失败：{error}"))?;
    let response = client
        .get(RELEASES_LATEST)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| transport_error(&error))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .map_err(|error| transport_error(&error))?;
    interpret_response(status, &body, current)
}

/// HTTP 状态 + 响应体 → 检查结果；抽成纯函数，便于不联网断言每条错误分类。
fn interpret_response(status: u16, body: &str, current: &str) -> Result<UpdateCheck, String> {
    // 仓库还没有已发布版本：不是错误，只是暂无更新可比较。
    if status == 404 {
        return Ok(evaluate_update(current, None));
    }
    if status == 403 || status == 429 {
        return Err("更新源限流，请稍后再试".to_string());
    }
    if !(200..300).contains(&status) {
        return Err(format!("更新源返回 HTTP {status}"));
    }
    let payload: serde_json::Value =
        serde_json::from_str(body).map_err(|error| format!("更新源响应不是合法 JSON：{error}"))?;
    let release = parse_release(&payload)?;
    Ok(evaluate_update(current, Some(release)))
}

fn transport_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "连接更新源超时，请检查网络".to_string()
    } else {
        format!("无法连接更新源：{error}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(tag: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/baosfeng/yilan/releases/tag/{tag}","published_at":"2026-12-24T00:00:00Z","body":"更新说明"}}"#
        )
    }

    #[test]
    fn newer_release_is_reported_as_available() {
        let result = interpret_response(200, &payload("v0.5.0"), "0.4.2").unwrap();
        assert!(result.available);
        assert_eq!(result.current, "0.4.2");
        let latest = result.latest.unwrap();
        assert_eq!(latest.version, "0.5.0");
        assert_eq!(latest.notes, "更新说明");
    }

    #[test]
    fn same_version_is_up_to_date() {
        let result = interpret_response(200, &payload("v0.4.2"), "0.4.2").unwrap();
        assert!(!result.available);
        assert_eq!(result.latest.unwrap().version, "0.4.2");
    }

    #[test]
    fn no_published_release_is_not_an_error() {
        let result = interpret_response(404, "{}", "0.4.2").unwrap();
        assert!(!result.available);
        assert_eq!(result.latest, None);
    }

    #[test]
    fn http_and_payload_failures_are_classified() {
        assert!(interpret_response(403, "", "0.4.2")
            .unwrap_err()
            .contains("限流"));
        assert!(interpret_response(429, "", "0.4.2")
            .unwrap_err()
            .contains("限流"));
        assert!(interpret_response(500, "", "0.4.2")
            .unwrap_err()
            .contains("HTTP 500"));
        assert!(interpret_response(200, "not json", "0.4.2")
            .unwrap_err()
            .contains("JSON"));
        assert!(
            interpret_response(200, r#"{"tag_name":"nightly"}"#, "0.4.2")
                .unwrap_err()
                .contains("版本号")
        );
    }
}
