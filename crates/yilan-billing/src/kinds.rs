//! 16 家 provider 的元数据（id 冻结，顺序 = 契约表顺序 + M13.10 追加 4 家 + M16.4 追加 3 家）。

use yilan_core::billing::refresh;

use crate::providers::deepseek::AuthMode;
use crate::providers::deepseek_platform;

/// 一家 provider 的静态元数据。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindSpec {
    /// 稳定 id（冻结）。
    pub kind_id: &'static str,
    /// 展示名。
    pub title: &'static str,
    /// 图标 symbol。
    pub symbol: &'static str,
    /// 默认 base URL（实例可覆盖，Open Design 必填）。
    pub base_url: &'static str,
    /// 额度路径；`None` = 需要多步请求（Open Design）。
    pub usage_path: Option<&'static str>,
    /// 是否提供用量明细（只有 Ollama）。
    pub supports_usage: bool,
    // 注意：这是**静态基线**；DeepSeek 的平台模式按认证类型动态叠加，见 [`supports_usage`]。
    /// 是否提供趋势图（只有 Ollama）。
    pub supports_series: bool,
}

impl KindSpec {
    /// 建议刷新间隔（秒）：Ollama / Open Design 60s，其余 300s。
    pub fn minimum_refresh_interval(&self) -> i64 {
        refresh::suggested_interval_secs(self.kind_id)
    }

    /// 是否没有单步 HTTP usage 路径（Open Design 先取工作区；Gemini 只有离线 CLI JSON 解码）。
    pub fn is_multi_step(&self) -> bool {
        self.usage_path.is_none()
    }
}

/// 16 家 provider，顺序即默认展示顺序。
pub const KINDS: [KindSpec; 16] = [
    KindSpec {
        kind_id: "claude",
        title: "Claude",
        symbol: "sparkles",
        base_url: "https://api.anthropic.com",
        usage_path: Some("/api/oauth/usage?cedar_ember=1"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "codex",
        title: "Codex",
        symbol: "terminal.fill",
        base_url: "https://chatgpt.com",
        usage_path: Some("/backend-api/wham/usage"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "cursor",
        title: "Cursor",
        symbol: "cursorarrow.rays",
        base_url: "https://cursor.com",
        usage_path: Some("/api/usage-summary"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "deepseek",
        title: "DeepSeek",
        symbol: "brain.head.profile",
        base_url: "https://api.deepseek.com",
        usage_path: Some("/user/balance"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "moonshot",
        title: "Moonshot / Kimi",
        symbol: "moon.stars",
        base_url: "https://api.moonshot.cn",
        usage_path: Some("/v1/users/me/balance"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "openrouter",
        title: "OpenRouter",
        symbol: "arrow.triangle.branch",
        base_url: "https://openrouter.ai",
        usage_path: Some("/api/v1/key"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "ollama",
        title: "Ollama",
        symbol: "cloud",
        base_url: "https://ollama.com",
        usage_path: Some("/api/balance"),
        supports_usage: true,
        supports_series: true,
    },
    KindSpec {
        kind_id: "open-design",
        title: "Open Design",
        symbol: "paintpalette",
        base_url: "https://amr-api.open-design.ai",
        usage_path: None,
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "opencode-go",
        title: "OpenCode Go",
        symbol: "terminal",
        base_url: "https://opencode.ai",
        usage_path: Some("/zen/go/v1/usage"),
        supports_usage: false,
        supports_series: false,
    },
    // ── M13.10 追加 4 家（OpenUsage 13 家口径）──
    KindSpec {
        kind_id: "copilot",
        title: "GitHub Copilot",
        symbol: "copilot",
        base_url: "https://api.github.com",
        usage_path: Some("/copilot_internal/user"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "gemini",
        title: "Gemini (Antigravity)",
        symbol: "gemini",
        // 无公开 HTTP 端点：只支持 `agy usage --json` 输出的离线解码（见 providers/gemini.rs）。
        base_url: "https://antigravity.google",
        usage_path: None,
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "zai",
        title: "Z.ai",
        symbol: "zai",
        base_url: "https://api.z.ai",
        usage_path: Some("/api/monitor/usage/quota/limit"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "grok",
        title: "Grok",
        symbol: "grok",
        base_url: "https://cli-chat-proxy.grok.com",
        usage_path: Some("/v1/billing?format=credits"),
        supports_usage: false,
        supports_series: false,
    },
    // ── M16.4 追加 3 家（OpenUsage 口径）；Antigravity 升级既有 gemini 为实时 CLI ──
    KindSpec {
        kind_id: "amp",
        title: "Amp",
        symbol: "amp",
        base_url: "https://ampcode.com",
        usage_path: Some("/api/internal?userDisplayBalanceInfo"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "devin",
        title: "Devin",
        symbol: "devin",
        base_url: "https://server.codeium.com",
        usage_path: Some("/exa.seat_management_pb.SeatManagementService/GetUserStatus"),
        supports_usage: false,
        supports_series: false,
    },
    KindSpec {
        kind_id: "muse",
        title: "Muse Code",
        symbol: "muse",
        base_url: "https://api.meta.ai",
        usage_path: Some("/muse-code/key"),
        supports_usage: false,
        supports_series: false,
    },
];

/// 按 id 取元数据。
pub fn spec(kind: &str) -> Option<&'static KindSpec> {
    KINDS.iter().find(|item| item.kind_id == kind)
}

/// 是否提供用量明细：静态基线 + DeepSeek 按认证类型动态给出（只有平台模式有）。
pub fn supports_usage(kind: &str, mode: Option<AuthMode>) -> bool {
    match kind {
        "deepseek" => mode == Some(AuthMode::Platform),
        _ => spec(kind).is_some_and(|spec| spec.supports_usage),
    }
}

/// 建议刷新间隔（秒）：DeepSeek 平台模式 WAF 敏感，至少 300s。
pub fn refresh_interval_secs(kind: &str, mode: Option<AuthMode>) -> i64 {
    let base = refresh::suggested_interval_secs(kind);
    if kind == "deepseek" && mode == Some(AuthMode::Platform) {
        base.max(deepseek_platform::MIN_REFRESH_SECS)
    } else {
        base
    }
}

/// Moonshot 币种：接口不返回币种，由 base URL 决定（`.ai` 国际站 USD，其余 CNY）。
pub fn moonshot_currency(base_url: &str) -> &'static str {
    if base_url.contains("moonshot.ai") {
        "USD"
    } else {
        "CNY"
    }
}

/// Ollama 默认用量范围（契约「24h」）。
pub const DEFAULT_USAGE_RANGE: &str = "24h";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_kinds_unique_and_ordered() {
        assert_eq!(KINDS.len(), 16);
        let ids: Vec<&'static str> = KINDS.iter().map(|kind| kind.kind_id).collect();
        assert_eq!(ids[0], "claude");
        assert_eq!(ids[7], "open-design");
        assert_eq!(ids[8], "opencode-go");
        assert_eq!(&ids[9..13], &["copilot", "gemini", "zai", "grok"]);
        assert_eq!(&ids[13..], &["amp", "devin", "muse"]);
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 16);
    }

    #[test]
    fn only_ollama_supports_usage() {
        for kind in &KINDS {
            assert_eq!(kind.supports_usage, kind.kind_id == "ollama");
            assert_eq!(kind.supports_series, kind.kind_id == "ollama");
        }
    }

    #[test]
    fn deepseek_usage_capability_depends_on_auth_mode() {
        let platform = Some(AuthMode::Platform);
        let api_key = Some(AuthMode::ApiKey);
        assert!(supports_usage("deepseek", platform), "平台模式有用量");
        assert!(!supports_usage("deepseek", api_key), "sk- 余额模式没有");
        assert!(!supports_usage("deepseek", None), "未配置没有");
        assert!(supports_usage("ollama", api_key));
        assert!(supports_usage("ollama", None));
        assert!(!supports_usage("claude", platform));
        assert!(!supports_usage("unknown", platform));
        assert_eq!(refresh_interval_secs("deepseek", platform), 300);
        assert_eq!(refresh_interval_secs("deepseek", api_key), 300);
        assert_eq!(refresh_interval_secs("ollama", None), 60);
    }

    #[test]
    fn refresh_intervals_follow_contract() {
        assert_eq!(spec("ollama").unwrap().minimum_refresh_interval(), 60);
        assert_eq!(spec("open-design").unwrap().minimum_refresh_interval(), 60);
        assert_eq!(spec("claude").unwrap().minimum_refresh_interval(), 300);
        assert_eq!(spec("opencode-go").unwrap().minimum_refresh_interval(), 300);
    }

    #[test]
    fn open_design_is_multi_step() {
        assert!(spec("open-design").unwrap().is_multi_step());
        assert!(!spec("deepseek").unwrap().is_multi_step());
        assert!(spec("unknown").is_none());
    }

    #[test]
    fn moonshot_currency_by_base_url() {
        assert_eq!(moonshot_currency("https://api.moonshot.ai"), "USD");
        assert_eq!(moonshot_currency("https://api.moonshot.cn"), "CNY");
        assert_eq!(moonshot_currency(""), "CNY");
    }
}
