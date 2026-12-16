//! 隔离端到端：本地 HTTP 合成响应走 `Fetcher` 全流程（reqwest → 状态码映射 → 解码）。
//!
//! 不联网、不碰真实凭据：服务只监听 127.0.0.1 的临时端口，响应是 OpenUsage 单测里的响应形状。
//! 运行（隔离 HOME，仅本进程可见）：
//! `HOME=/tmp/m13-billing-home cargo test -p yilan-billing --test synthetic_refresh -- --nocapture`

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use yilan_billing::{FetchRequest, Fetcher};

struct MockServer {
    base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start(status: u16, extra_headers: &[(&str, &str)], body: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
        listener.set_nonblocking(true).expect("nonblocking");
        let address = listener.local_addr().expect("local addr");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let body = body.to_string();
        let headers: Vec<(String, String)> = extra_headers
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect();
        let recorded = Arc::clone(&requests);
        let halt = Arc::clone(&stop);
        let handle = thread::spawn(move || loop {
            if halt.load(Ordering::Relaxed) {
                break;
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let mut buffer = Vec::new();
                    let mut chunk = [0u8; 1024];
                    loop {
                        match stream.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(read) => {
                                buffer.extend_from_slice(&chunk[..read]);
                                if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    recorded
                        .lock()
                        .expect("requests lock")
                        .push(String::from_utf8_lossy(&buffer).to_string());
                    let reason = match status {
                        200 => "OK",
                        401 => "Unauthorized",
                        403 => "Forbidden",
                        412 => "Precondition Failed",
                        429 => "Too Many Requests",
                        _ => "Error",
                    };
                    let mut response = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                        body.len()
                    );
                    for (name, value) in &headers {
                        response.push_str(&format!("{name}: {value}\r\n"));
                    }
                    response.push_str("\r\n");
                    response.push_str(&body);
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        });
        Self {
            base_url: format!("http://{address}"),
            requests,
            stop,
            handle: Some(handle),
        }
    }

    fn last_request(&self) -> String {
        self.requests
            .lock()
            .expect("requests lock")
            .last()
            .cloned()
            .unwrap_or_default()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn fetcher() -> Fetcher {
    Fetcher::with_proxy(None).expect("fetcher without proxy")
}

fn request<'a>(kind: &'a str, base_url: &'a str, credential: &'a str) -> FetchRequest<'a> {
    FetchRequest {
        kind,
        base_url,
        credential,
        range: "",
    }
}

const COPILOT_BODY: &str = r#"{
  "copilot_plan":"pro",
  "quota_reset_date":"2025-12-01",
  "quota_snapshots":{
    "premium_interactions":{"entitlement":100,"remaining":75,"percent_remaining":75},
    "completions":{"entitlement":50,"remaining":40,"percent_remaining":80}
  }
}"#;

const ZAI_BODY: &str = r#"{
  "code":200,"success":true,
  "data":{"limits":[
    {"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":17,"nextResetTime":1782724971179},
    {"type":"TOKENS_LIMIT","unit":6,"number":1,"percentage":3,"nextResetTime":1783305486997}
  ]}
}"#;

const GROK_BODY: &str = r#"{
  "config":{
    "currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"2026-06-30T21:36:52.140114+00:00","end":"2026-07-07T21:36:52.140114+00:00"},
    "creditUsagePercent":99,
    "onDemandCap":{"val":2500}
  }
}"#;

#[tokio::test(flavor = "current_thread")]
async fn copilot_refresh_uses_token_scheme_and_decodes_snapshots() {
    let server = MockServer::start(200, &[], COPILOT_BODY);
    let decoded = fetcher()
        .fetch(&request("copilot", &server.base_url, "gho_FAKE_TOKEN"))
        .await
        .expect("copilot synthetic fetch");
    let request = server.last_request();
    let lower = request.to_ascii_lowercase();
    assert!(
        request.starts_with("GET /copilot_internal/user HTTP/1.1"),
        "{request}"
    );
    assert!(
        lower.contains("authorization: token gho_fake_token"),
        "{request}"
    );
    assert!(lower.contains("editor-version: vscode/1.96.2"), "{request}");
    assert!(
        lower.contains("x-github-api-version: 2025-04-01"),
        "{request}"
    );
    assert_eq!(decoded.balance.limits.len(), 2);
    assert_eq!(
        decoded.balance.limit("copilot-premium").unwrap().remaining,
        Some(0.75)
    );
    println!(
        "copilot: {} windows / premium remaining {:?} / request headers OK",
        decoded.balance.limits.len(),
        decoded.balance.limit("copilot-premium").unwrap().remaining
    );
}

#[tokio::test(flavor = "current_thread")]
async fn zai_refresh_uses_bearer_and_decodes_session_and_weekly() {
    let server = MockServer::start(200, &[], ZAI_BODY);
    let decoded = fetcher()
        .fetch(&request("zai", &server.base_url, "zai-FAKE-KEY"))
        .await
        .expect("zai synthetic fetch");
    let request = server.last_request();
    let lower = request.to_ascii_lowercase();
    assert!(
        request.starts_with("GET /api/monitor/usage/quota/limit HTTP/1.1"),
        "{request}"
    );
    assert!(
        lower.contains("authorization: bearer zai-fake-key"),
        "{request}"
    );
    assert_eq!(decoded.balance.limits.len(), 2);
    assert_eq!(
        decoded.balance.limit("zai-session").unwrap().remaining,
        Some(0.83)
    );
    assert_eq!(
        decoded.balance.limit("zai-weekly").unwrap().remaining,
        Some(0.97)
    );
    println!(
        "zai: {} windows / session 83% remaining / weekly 97% remaining",
        decoded.balance.limits.len()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn grok_refresh_sends_token_auth_header_and_decodes_weekly() {
    let server = MockServer::start(200, &[], GROK_BODY);
    let decoded = fetcher()
        .fetch(&request("grok", &server.base_url, "grok_FAKE_TOKEN"))
        .await
        .expect("grok synthetic fetch");
    let request = server.last_request();
    let lower = request.to_ascii_lowercase();
    assert!(
        request.starts_with("GET /v1/billing?format=credits HTTP/1.1"),
        "{request}"
    );
    assert!(
        lower.contains("authorization: bearer grok_fake_token"),
        "{request}"
    );
    assert!(
        lower.contains("x-xai-token-auth: xai-grok-cli"),
        "{request}"
    );
    let weekly = decoded.balance.limit("grok-weekly").unwrap();
    assert!((weekly.remaining.unwrap() - 0.01).abs() < 1e-9);
    assert_eq!(weekly.window.as_ref().unwrap().duration_secs, 604_800);
    println!("grok: weekly remaining {:?}", weekly.remaining);
}

#[tokio::test(flavor = "current_thread")]
async fn http_statuses_map_to_domain_error_kinds_through_fetcher() {
    let server = MockServer::start(429, &[("Retry-After", "30")], r#"{"code":429}"#);
    let error = fetcher()
        .fetch(&request("zai", &server.base_url, "tok"))
        .await
        .expect_err("429 must fail");
    assert_eq!(error.kind_str(), "rate_limited");
    assert_eq!(error.retry_after_secs, Some(30));

    let server = MockServer::start(401, &[], r#"{"code":401}"#);
    let error = fetcher()
        .fetch(&request("copilot", &server.base_url, "tok"))
        .await
        .expect_err("401 must fail");
    assert_eq!(error.kind_str(), "unauthorized");

    let server = MockServer::start(403, &[], r#"{"message":"no access"}"#);
    let error = fetcher()
        .fetch(&request("zai", &server.base_url, "tok"))
        .await
        .expect_err("403 must fail");
    assert_eq!(error.kind_str(), "forbidden");

    let server = MockServer::start(412, &[], r#"{"error":"This account has no personal team"}"#);
    let error = fetcher()
        .fetch(&request("grok", &server.base_url, "tok"))
        .await
        .expect_err("412 must fail");
    assert_eq!(error.kind_str(), "forbidden");
    assert_eq!(error.user_message(), "团队账号没有个人额度");
    println!("http errors: 429/401/403/412 mapped as expected");
}

#[tokio::test(flavor = "current_thread")]
async fn gemini_decodes_antigravity_cli_json_offline_and_fetch_states_limitation() {
    let body = r#"{
      "status":"SUCCESS",
      "command":{"name":"usage","data":{"groups":[
        {"buckets":[
          {"id":"gemini-5h","window":"5h","remaining_fraction":0.8,"reset_time":"2026-12-07T01:02:03.123Z"},
          {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.25}
        ]}
      ]}}
    }"#;
    let decoded = yilan_billing::decode_body("gemini", body).expect("offline decode");
    assert_eq!(decoded.balance.limits.len(), 2);
    assert_eq!(
        decoded.balance.limit("gemini-weekly").unwrap().remaining,
        Some(0.25)
    );
    let error = fetcher()
        .fetch(&request("gemini", "http://127.0.0.1:9", "tok"))
        .await
        .expect_err("gemini has no HTTP endpoint");
    assert_eq!(error.kind_str(), "invalid");
    assert!(
        error.user_message().contains("Antigravity CLI"),
        "{}",
        error.user_message()
    );
    println!("gemini: offline decode 2 windows; fetch clearly reports CLI-only limitation");
}
