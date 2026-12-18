//! 拉取编排：按 kind 装配请求 → 取响应 → 纯函数解码 → 折算相对重置时刻。
//!
//! 只有三类 provider 需要特殊路径：
//! - `open-design`：两步请求（工作区 → 编码计划），workspace id 进程内缓存，401 清空；
//! - `ollama`：余额 + 用量两个端点；
//! - `gemini`（Antigravity）：无 HTTP 端点，执行本机 `agy usage --json`（30s 超时）；
//!   Amp / Devin / Muse 走各自的 JSON POST，由 `http::request_for` 装配。

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::decode::Decoded;
use crate::error::{BillingError, ErrorKind};
use crate::http::{self, Client};
use crate::kinds;
use crate::providers;
use crate::providers::deepseek;
use crate::providers::deepseek_platform;
use crate::proxy::ProxySpec;

/// 一次拉取的入参（不含任何日志写入）。
pub struct FetchRequest<'a> {
    pub kind: &'a str,
    /// 实例覆盖的 base URL；空串 = 用注册表默认。
    pub base_url: &'a str,
    pub credential: &'a str,
    /// 用量范围（`24h` / `7d` / `30d`），只有 Ollama 用。
    pub range: &'a str,
}

/// 拉取器（持有一个 reqwest 客户端 + Open Design 的 workspace 缓存）。
pub struct Fetcher {
    client: Client,
    workspace_id: Mutex<Option<String>>,
    /// Antigravity CLI 路径（构造时探测；`None` = 本机没有 `agy`）。
    agy_path: Option<PathBuf>,
}

impl Fetcher {
    /// 自动探测代理（env → macOS 系统代理 → 直连）。
    pub fn new() -> Result<Self, BillingError> {
        Self::with_proxy(crate::proxy::detect())
    }

    pub fn with_proxy(proxy: Option<ProxySpec>) -> Result<Self, BillingError> {
        let agy_path = providers::gemini::home_dir()
            .and_then(|home| providers::gemini::find_executable(&home));
        Self::with_agy_path(proxy, agy_path)
    }

    /// 指定 Antigravity CLI 路径（测试 / 调试注入；`None` 等价于本机未安装）。
    pub fn with_agy_path(
        proxy: Option<ProxySpec>,
        agy_path: Option<PathBuf>,
    ) -> Result<Self, BillingError> {
        Ok(Self {
            client: Client::with_proxy(proxy)?,
            workspace_id: Mutex::new(None),
            agy_path,
        })
    }

    /// 实际生效的代理（日志 / 设置页展示用）。
    pub fn proxy(&self) -> Option<&ProxySpec> {
        self.client.proxy()
    }

    /// 拉一家 provider 的额度（相对重置时刻已折算成绝对毫秒）。
    pub async fn fetch(&self, request: &FetchRequest<'_>) -> Result<Decoded, BillingError> {
        if kinds::spec(request.kind).is_none() {
            return Err(BillingError::new(ErrorKind::Invalid, "未知的 provider"));
        }
        match request.kind {
            "open-design" => self.fetch_open_design(request).await,
            "ollama" => self.fetch_ollama(request).await,
            // DeepSeek 两条数据线：sk- 走官方余额，其它走平台用量（会话 Bearer + Cookie）。
            "deepseek"
                if deepseek::detect_mode(request.credential) == deepseek::AuthMode::Platform =>
            {
                self.fetch_deepseek_platform(request).await
            }
            // Antigravity 无 HTTP 端点：执行本地 `agy usage --json`（阻塞进程放到 blocking pool）。
            "gemini" => {
                let agy_path = self.agy_path.clone();
                tokio::task::spawn_blocking(move || match agy_path {
                    Some(path) => providers::gemini::run_usage(
                        &path,
                        std::time::Duration::from_secs(providers::gemini::CLI_TIMEOUT_SECS),
                    ),
                    None => Err(BillingError::new(
                        ErrorKind::Invalid,
                        providers::gemini::INSTALL_HINT,
                    )),
                })
                .await
                .map_err(|_| {
                    BillingError::new(ErrorKind::Transport, "Antigravity CLI 任务异常终止")
                })?
            }
            _ => {
                let http_request = http::request_for(
                    request.kind,
                    request.base_url,
                    request.credential,
                    request.range,
                )?;
                let body = self.client.get(&http_request).await?;
                let decoded = decode_with_base(request.kind, request.base_url, &body)?;
                Ok(decoded.resolve_relative_resets(now_ms()))
            }
        }
    }

    async fn fetch_ollama(&self, request: &FetchRequest<'_>) -> Result<Decoded, BillingError> {
        let balance_request = http::request_for(
            "ollama",
            request.base_url,
            request.credential,
            request.range,
        )?;
        let body = self.client.get(&balance_request).await?;
        let balance = providers::ollama::decode_balance(&body).map_err(BillingError::from)?;

        // 用量失败不影响余额展示（契约第 9 条：失败保留可用数据）
        let usage_request =
            http::ollama_usage_request(request.base_url, request.credential, request.range)?;
        let usage = match self.client.get(&usage_request).await {
            Ok(body) => providers::ollama::decode_usage(&body, request.range).ok(),
            Err(_) => None,
        };
        Ok(balance.with_usage(usage).resolve_relative_resets(now_ms()))
    }

    /// DeepSeek 平台用量：amount（token 四桶）+ cost（花费金额）。
    ///
    /// 窗口固定「前 7 天 00:00 → 今天 00:00 CST」（今天的账还没结算，接口查不到）。
    /// cost 失败不影响 token 用量（契约第 9 条：失败保留可用数据）。
    async fn fetch_deepseek_platform(
        &self,
        request: &FetchRequest<'_>,
    ) -> Result<Decoded, BillingError> {
        let (start, end) = deepseek_platform::window_bounds(now_ms());
        let amount_request = http::deepseek_platform_request(
            http::PlatformEndpoint::Amount,
            start,
            end,
            request.credential,
        )?;
        let amount_body = self.client.get(&amount_request).await?;
        let cost_request = http::deepseek_platform_request(
            http::PlatformEndpoint::Cost,
            start,
            end,
            request.credential,
        )?;
        let cost_body = self.client.get(&cost_request).await.ok();
        deepseek_platform::decode(&amount_body, cost_body.as_deref())
            .map_err(BillingError::from)
            .map(|decoded| decoded.resolve_relative_resets(now_ms()))
    }

    async fn fetch_open_design(&self, request: &FetchRequest<'_>) -> Result<Decoded, BillingError> {
        let base = http::normalize_base("open-design", request.base_url);
        let mut workspace = self
            .workspace_id
            .lock()
            .ok()
            .and_then(|guard| guard.clone());

        if workspace.is_none() {
            let list_request = http::open_design_request(&base, request.credential, None)?;
            let body = self.client.get(&list_request).await?;
            let found =
                providers::open_design::decode_workspace_id(&body).map_err(BillingError::from)?;
            if let Ok(mut guard) = self.workspace_id.lock() {
                *guard = Some(found.clone());
            }
            workspace = Some(found);
        }

        let Some(workspace) = workspace else {
            return Err(BillingError::new(
                ErrorKind::Invalid,
                "账号下没有可用工作区",
            ));
        };
        let usage_request = http::open_design_request(&base, request.credential, Some(&workspace))?;
        let body = match self.client.get(&usage_request).await {
            Ok(body) => body,
            Err(error) => {
                if error.kind == ErrorKind::Unauthorized {
                    // 契约：401 清空 workspace 缓存，下一轮重新取
                    if let Ok(mut guard) = self.workspace_id.lock() {
                        *guard = None;
                    }
                }
                return Err(error);
            }
        };
        let decoded = providers::open_design::decode(&body).map_err(BillingError::from)?;
        Ok(decoded.resolve_relative_resets(now_ms()))
    }
}

/// Moonshot 的币种由 base URL 决定，其余 provider 走统一分发。
fn decode_with_base(kind: &str, base_url: &str, body: &str) -> Result<Decoded, BillingError> {
    if kind == "moonshot" {
        let currency = kinds::moonshot_currency(base_url);
        return providers::moonshot::decode_for(body, currency).map_err(BillingError::from);
    }
    providers::decode(kind, body).map_err(BillingError::from)
}

/// 当前时刻（毫秒）。
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
