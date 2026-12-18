//! 链接预览后台抓取（M16.4 · G6）：单 worker + 有界队列；SSRF 白名单 / DNS 校验 / 逐跳重定向校验。
//!
//! 日志只写 content_hash 前 8 位，不写 URL 正文；失败写 status=failed 的空元数据，不塞假标题。

use std::net::SocketAddr;
use std::sync::mpsc::{sync_channel, Receiver, TrySendError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tauri::AppHandle;
use yilan_core::clipboard::model::reason;
use yilan_core::clipboard::{
    domain_of, is_fresh, is_public_ip, parse_page, previewable_url, ClipKind, ClipLinkMeta,
    ClipRow, ParsedPage, FETCH_TIMEOUT_MS, MAX_BODY_BYTES, MAX_REDIRECTS,
};
use yilan_store::Store;

use super::{emit_changed, now_secs, ClipboardState};

const QUEUE_CAPACITY: usize = 16;
const USER_AGENT: &str = "Mozilla/5.0 (compatible; YilanLinkPreview/1.0)";

/// 一个待抓取的链接：content_hash 作缓存键（同一条重复复制不重复抓）。
pub struct LinkJob {
    pub content_hash: String,
    pub url: String,
}

/// 启动单 worker：注册发送端并起线程；重复调用无副作用。
pub fn start(app: AppHandle, state: Arc<ClipboardState>) {
    let (tx, rx) = sync_channel(QUEUE_CAPACITY);
    if state.link_tx.set(tx).is_err() {
        return;
    }
    thread::spawn(move || worker(app, state, rx));
}

/// 采集 upsert 后入队：仅文本 URL、未标敏感、开关开、缓存不新鲜。
pub fn enqueue_after_capture(state: &ClipboardState, row: &ClipRow) {
    enqueue(state, row);
}

/// 列表返回后补历史 / 过期条目（队列满即停，不阻塞命令）。
pub fn warm(state: &ClipboardState, rows: &[ClipRow]) {
    if !state.settings.current().clipboard.link_preview_enabled {
        return;
    }
    let Some(store) = state.store.as_ref() else {
        return;
    };
    let now = now_secs();
    for row in rows {
        if !needs_fetch(row, store, now) {
            continue;
        }
        if !send(state, row) {
            break;
        }
    }
}

fn enqueue(state: &ClipboardState, row: &ClipRow) {
    if !state.settings.current().clipboard.link_preview_enabled {
        return;
    }
    let Some(store) = state.store.as_ref() else {
        return;
    };
    if !needs_fetch(row, store, now_secs()) {
        return;
    }
    let _ = send(state, row);
}

/// 这条行是否值得发网：文本 URL、未敏感、可预览、缓存缺失或过期。
fn needs_fetch(row: &ClipRow, store: &Store, now: f64) -> bool {
    if row.kind != ClipKind::Text || row.is_secret {
        return false;
    }
    if previewable_url(row.text.as_deref().unwrap_or("")).is_none() {
        return false;
    }
    match store.get_url_meta(&row.content_hash) {
        Ok(Some(meta)) => !is_fresh(&meta.status, meta.fetched_at, now),
        _ => true,
    }
}

fn send(state: &ClipboardState, row: &ClipRow) -> bool {
    let Some(url) = row.text.as_deref().and_then(previewable_url) else {
        return false;
    };
    let Some(tx) = state.link_tx.get() else {
        return false;
    };
    let Ok(mut inflight) = state.link_inflight.lock() else {
        return false;
    };
    if !inflight.insert(row.content_hash.clone()) {
        return false;
    }
    let job = LinkJob {
        content_hash: row.content_hash.clone(),
        url,
    };
    match tx.try_send(job) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
            inflight.remove(&row.content_hash);
            false
        }
    }
}

fn worker(app: AppHandle, state: Arc<ClipboardState>, rx: Receiver<LinkJob>) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("yilan: 链接预览网络运行时不���用 {err}");
            return;
        }
    };
    while let Ok(job) = rx.recv() {
        let outcome = run_job(&state, &runtime, &job);
        match outcome {
            Ok(true) => {
                let count = state
                    .store
                    .as_ref()
                    .and_then(|store| store.count().ok())
                    .unwrap_or(0);
                emit_changed(&app, reason::LINK, count);
            }
            Ok(false) => {}
            Err(err) => eprintln!(
                "yilan: 链接预览抓取失败（{}）{err}",
                short_hash(&job.content_hash)
            ),
        }
        if let Ok(mut inflight) = state.link_inflight.lock() {
            inflight.remove(&job.content_hash);
        }
    }
}

/// 返回 Ok(true) = 写入了 status=ok 的缓存（需要刷新 UI）；Ok(false) = 跳过 / 失败已记 failed。
fn run_job(
    state: &ClipboardState,
    runtime: &tokio::runtime::Runtime,
    job: &LinkJob,
) -> Result<bool, String> {
    let store = state.store.as_ref().ok_or("数据库不可用")?;
    if !state.settings.current().clipboard.link_preview_enabled {
        return Ok(false);
    }
    let now = now_secs();
    match store
        .get_by_hash(&job.content_hash)
        .map_err(|err| err.to_string())?
    {
        Some(row) if !row.is_secret => {}
        _ => return Ok(false),
    }
    if let Some(meta) = store
        .get_url_meta(&job.content_hash)
        .map_err(|err| err.to_string())?
    {
        if is_fresh(&meta.status, meta.fetched_at, now) {
            return Ok(false);
        }
    }
    match fetch_meta(runtime, &job.url) {
        Ok(page) => {
            let meta = ClipLinkMeta {
                content_hash: job.content_hash.clone(),
                url: job.url.clone(),
                title: page.title,
                site: domain_of(&job.url),
                icon: page.icon,
                image: page.image,
                fetched_at: now,
                status: "ok".to_string(),
            };
            store.put_url_meta(&meta).map_err(|err| err.to_string())?;
            Ok(true)
        }
        Err(_) => {
            let meta = ClipLinkMeta {
                content_hash: job.content_hash.clone(),
                url: job.url.clone(),
                fetched_at: now,
                status: "failed".to_string(),
                ..ClipLinkMeta::default()
            };
            store.put_url_meta(&meta).map_err(|err| err.to_string())?;
            Ok(false)
        }
    }
}

fn short_hash(hash: &str) -> &str {
    hash.get(..8).unwrap_or(hash)
}

/// 重定向目标：相对当前地址解析，并重新过 SSRF 白名单；被拒绝返回 None。
fn redirect_target(current: &str, location: &str) -> Option<String> {
    let base = url::Url::parse(current).ok()?;
    let next = base.join(location).ok()?;
    previewable_url(next.as_str())
}

fn fetch_meta(runtime: &tokio::runtime::Runtime, url: &str) -> Result<ParsedPage, String> {
    fetch_meta_with_timeout(runtime, url, FETCH_TIMEOUT_MS)
}

fn fetch_meta_with_timeout(
    runtime: &tokio::runtime::Runtime,
    url: &str,
    timeout_ms: u64,
) -> Result<ParsedPage, String> {
    runtime.block_on(async {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
        let mut current = previewable_url(url).ok_or_else(|| "URL 不在白名单内".to_string())?;
        for _ in 0..=MAX_REDIRECTS {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err("超时".to_string());
            }
            let client = build_client(&current, remaining).await?;
            let response = tokio::time::timeout(remaining, client.get(&current).send())
                .await
                .map_err(|_| "超时".to_string())?
                .map_err(|err| transport_reason(&err))?;
            let status = response.status();
            if status.is_redirection() {
                let location = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| "重定向缺少 Location".to_string())?;
                current = redirect_target(&current, location)
                    .ok_or_else(|| "重定向目标被拒绝".to_string())?;
                continue;
            }
            if !status.is_success() {
                return Err(format!("HTTP {}", status.as_u16()));
            }
            let mut body: Vec<u8> = Vec::new();
            let mut response = response;
            loop {
                let left = deadline.saturating_duration_since(tokio::time::Instant::now());
                if left.is_zero() {
                    break;
                }
                match tokio::time::timeout(left, response.chunk()).await {
                    Ok(Ok(Some(chunk))) => {
                        let take = (MAX_BODY_BYTES - body.len()).min(chunk.len());
                        body.extend_from_slice(&chunk[..take]);
                        if body.len() >= MAX_BODY_BYTES {
                            break;
                        }
                    }
                    Ok(Ok(None)) => break,
                    Ok(Err(_)) => break,
                    Err(_) => break,
                }
            }
            if body.is_empty() {
                return Err("响应体为空或超时".to_string());
            }
            let html = String::from_utf8_lossy(&body);
            return Ok(parse_page(&html, &current));
        }
        Err("重定向过多".to_string())
    })
}

/// DNS 解析 → 全部必须公网 → 用首个公网地址钉住连接（`resolve`），降低 DNS rebinding 窗口。
async fn build_client(url: &str, timeout: Duration) -> Result<reqwest::Client, String> {
    let parsed = url::Url::parse(url).map_err(|_| "URL 解析失败".to_string())?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL 缺少主机".to_string())?
        .to_string();
    let port = parsed.port_or_known_default().unwrap_or(443);
    let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| "域名解析失败".to_string())?
        .collect();
    if resolved.is_empty() {
        return Err("域名解析无结果".to_string());
    }
    if resolved.iter().any(|addr| !is_public_ip(addr.ip())) {
        return Err("解析到非公网地址".to_string());
    }
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .connect_timeout(timeout)
        .user_agent(USER_AGENT);
    // 复用额度模块的代理探测：环境变量 → macOS 系统代理 → 直连（Finder 启动不继承 shell env）。
    if let Some(spec) = yilan_billing::proxy::detect() {
        if let Ok(proxy) = reqwest::Proxy::all(spec.url().as_str()) {
            builder = builder.proxy(proxy);
        }
    }
    if matches!(parsed.host(), Some(url::Host::Domain(_))) {
        builder = builder.resolve(&host, resolved[0]);
    }
    builder
        .build()
        .map_err(|err| format!("HTTP 客户端初始化失败：{}", err.without_url()))
}

fn transport_reason(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "超时".to_string()
    } else if error.is_connect() {
        "连接失败".to_string()
    } else {
        "请求失败".to_string()
    }
}

/// 真实联网抓取冒烟（默认忽略）：`HTTPS_PROXY=http://127.0.0.1:7890 cargo test -p yilan-desktop link_preview_live -- --ignored --nocapture`。
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_targets_are_revalidated() {
        assert_eq!(
            redirect_target("https://example.com/a/b", "/c").as_deref(),
            Some("https://example.com/c")
        );
        assert_eq!(
            redirect_target("https://example.com/a", "https://example.org/x").as_deref(),
            Some("https://example.org/x")
        );
        assert!(redirect_target("https://example.com/a", "http://127.0.0.1/x").is_none());
        assert!(redirect_target("https://example.com/a", "file:///etc/passwd").is_none());
        assert!(redirect_target("https://example.com/a", "http://localhost/").is_none());
    }

    #[test]
    #[ignore]
    fn link_preview_live_example_com() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("运行时");
        // 生产抓取预算 2s（FETCH_TIMEOUT_MS）；本机经代理首包 ~1.9s，冒烟用 8s 只验证真实页面解析。
        let page = fetch_meta_with_timeout(&runtime, "https://example.com/", 8_000)
            .expect("抓取 example.com");
        let title = page.title.unwrap_or_default();
        println!("live title = {title}");
        assert!(
            title.to_ascii_lowercase().contains("example"),
            "标题：{title}"
        );
    }
}
