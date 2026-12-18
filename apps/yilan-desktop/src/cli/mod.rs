//! `--cli <command>`：一次性命令行入口（状态 / Token / 额度 / 版本 / OCR / 历史导出）。
//!
//! 规则：不建窗口、不启动 Tauri 事件循环、结果写 stdout 后由调用方退出。
//! 数据只读本地 JSON 与 SQLite 缓存；读不到时对应字段为 `null`，不伪造 0。

mod clipboard;
mod metrics;
mod network;
mod ocr;
mod report;
#[cfg(test)]
mod tests;

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use yilan_core::metrics::HistoryRange;
use yilan_platform::paths;

pub use metrics::*;
pub use network::*;
pub use report::*;

pub const APP_NAME: &str = "yilan";
/// 版本来自 workspace（`version.env` → `Cargo.toml` → 编译期常量），不另存一份。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 子命令白名单：只在这里登记，未知命令直接报错。
pub const COMMANDS: [&str; 8] = [
    "status", "token", "billing", "version", "ocr", "metrics", "network", "clipboard",
];

pub const USAGE: &str = "用法：yilan-desktop --cli <status|token|billing|version|ocr|metrics|network|clipboard> [--json|--csv]\n      yilan-desktop --cli token [--offline] [--json|--csv]\n      yilan-desktop --cli ocr [--privacy] <png>\n      yilan-desktop --cli metrics [--range <1h|6h|24h|7d>] [--json|--csv]\n      yilan-desktop --cli network [--minutes <1-60>] [--json|--csv]\n      yilan-desktop --cli clipboard list [--json] [--limit N]\n      yilan-desktop --cli clipboard search <query> [--json] [--mode fuzzy|exact|regex] [--limit N]";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Token,
    Billing,
    Version,
    Ocr,
    Metrics,

    Network,

    Clipboard,
    Help,
}

impl Command {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "token" => Some(Self::Token),
            "billing" => Some(Self::Billing),
            "version" => Some(Self::Version),
            "ocr" => Some(Self::Ocr),
            "metrics" => Some(Self::Metrics),

            "network" => Some(Self::Network),

            "clipboard" => Some(Self::Clipboard),
            "help" | "-h" | "--help" => Some(Self::Help),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Token => "token",
            Self::Billing => "billing",
            Self::Version => "version",
            Self::Ocr => "ocr",
            Self::Metrics => "metrics",

            Self::Network => "network",

            Self::Clipboard => "clipboard",
            Self::Help => "help",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub command: Command,
    pub format: OutputFormat,
    /// 只给 `ocr` 用：定位参数（图片路径）与它独有的 flag（`--privacy`）。
    /// 其余子命令保持「多一个参数就是用法错误」的既有语义。
    pub args: Vec<String>,
    /// 只给 `metrics` 用：历史查询范围（缺省 24h，契约见 docs/m16/sys-metrics.md）。
    pub range: HistoryRange,
    /// 只给 `network` 用：聚合窗口分钟数（缺省 60，合法 1..=60，契约见 docs/m16/m164-net-history.md）。
    pub minutes: u32,
    /// 只给 `token` 用：强制使用内嵌定价快照（跳过缓存与网络，契约见 docs/m16/sys-price.md）。
    pub offline: bool,
    /// 只给 `clipboard` 用：子命令 / query / 模式 / 条数（契约见 docs/m16/m164-clip-extra.md §4）。
    pub clip: Option<clipboard::ClipInvocation>,
}

/// 输出形态：JSON（默认）与 CSV（`token` 会话级 CSV、`metrics` 历史表 CSV）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputFormat {
    #[default]
    Json,
    Csv,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliError {
    MissingCommand,
    UnknownCommand(String),
    ExtraArgument(String),
    MissingValue(String),
    InvalidRange(String),

    InvalidMinutes(String),

    MissingClipboardSubcommand,
    InvalidClipboardSubcommand(String),
    InvalidClipboardMode(String),
    InvalidClipboardLimit(String),
    MissingClipboardQuery,
    InvalidRegex(String),
}

impl CliError {
    /// 用法错误统一退出码 2（与「运行期失败 = 1」区分）。
    pub fn exit_code(&self) -> i32 {
        2
    }

    pub fn message(&self) -> String {
        let head = match self {
            Self::MissingCommand => "--cli 缺少子命令".to_string(),
            Self::UnknownCommand(name) => format!("未知子命令 `{name}`"),
            Self::ExtraArgument(arg) => format!("多余的参数 `{arg}`"),
            Self::MissingValue(flag) => format!("参数 `{flag}` 缺少取值"),
            Self::InvalidRange(raw) => format!("非法 range `{raw}`（只接受 1h / 6h / 24h / 7d）"),

            Self::InvalidMinutes(raw) => format!("非法 minutes `{raw}`（只接受 1–60 的整数）"),

            Self::MissingClipboardSubcommand => {
                "clipboard 缺少子命令（list 或 search）".to_string()
            }
            Self::InvalidClipboardSubcommand(raw) => {
                format!("未知 clipboard 子命令 `{raw}`（只接受 list / search）")
            }
            Self::InvalidClipboardMode(raw) => {
                format!("非法 --mode `{raw}`（只接受 fuzzy / exact / regex）")
            }
            Self::InvalidClipboardLimit(raw) => {
                format!("非法 --limit `{raw}`（只接受 1..=500 的整数）")
            }
            Self::MissingClipboardQuery => "clipboard search 缺少 query".to_string(),
            Self::InvalidRegex(message) => message.clone(),
        };
        format!("{head}\n{USAGE}")
    }
}

/// 解析参数：`None` = 正常 GUI 启动；`Some` = 走 CLI。
/// 只有 `--cli`（或 `--cli=<cmd>`）才进入 CLI，其余参数（macOS 的 `-psn_*` 等）忽略。
pub fn parse_args<I>(args: I) -> Result<Option<Invocation>, CliError>
where
    I: IntoIterator<Item = String>,
{
    let mut rest = args.into_iter();
    while let Some(arg) = rest.next() {
        if let Some(raw) = arg.strip_prefix("--cli=") {
            return finish(raw, rest);
        }
        if arg == "--cli" {
            let raw = rest.next().ok_or(CliError::MissingCommand)?;
            return finish(&raw, rest);
        }
    }
    Ok(None)
}

fn finish<I>(raw: &str, mut rest: I) -> Result<Option<Invocation>, CliError>
where
    I: Iterator<Item = String>,
{
    let command = Command::parse(raw).ok_or_else(|| CliError::UnknownCommand(raw.to_string()))?;
    let mut format = OutputFormat::Json;
    let mut range = HistoryRange::Day;
    let mut minutes = yilan_core::network_history::NETWORK_HISTORY_DEFAULT_MINUTES;
    let mut offline = false;
    let mut args: Vec<String> = Vec::new();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--json" => format = OutputFormat::Json,
            "--csv" if command == Command::Clipboard => {
                return Err(CliError::ExtraArgument(arg));
            }
            "--csv" => format = OutputFormat::Csv,
            "--offline" if command == Command::Token => offline = true,
            "--range" if command == Command::Metrics => {
                let raw = rest
                    .next()
                    .ok_or_else(|| CliError::MissingValue("--range".to_string()))?;
                range = HistoryRange::parse(&raw).ok_or(CliError::InvalidRange(raw))?;
            }
            "--minutes" if command == Command::Network => {
                let raw = rest
                    .next()
                    .ok_or_else(|| CliError::MissingValue("--minutes".to_string()))?;
                minutes = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|value| (1..=60).contains(value))
                    .ok_or(CliError::InvalidMinutes(raw))?;
            }
            _ if command == Command::Ocr || command == Command::Clipboard => args.push(arg),
            _ => return Err(CliError::ExtraArgument(arg)),
        }
    }
    let clip = match command {
        Command::Clipboard => Some(clipboard::parse(&args)?),
        _ => None,
    };
    Ok(Some(Invocation {
        command,
        format,
        args,
        range,
        minutes,
        offline,
        clip,
    }))
}

/// 执行一个子命令，返回进程退出码；输出只走 stdout / stderr。
pub fn execute(invocation: Invocation) -> i32 {
    if invocation.command == Command::Help {
        println!("{USAGE}");
        return 0;
    }
    // `ocr` 自己序列化（文本块 / 隐私候选两种载荷），不走下面的 report 分支；
    // `--json` / `--csv` 对它都按 JSON 输出，与其它子命令的默认形态一致。
    if invocation.command == Command::Ocr {
        return ocr::execute(&invocation.args);
    }
    let dir = config_dir();
    let db = dir.as_deref().map(|dir| dir.join(paths::CLIPBOARD_DB));
    if invocation.command == Command::Clipboard {
        let Some(clip) = invocation.clip.as_ref() else {
            return 2;
        };
        return clipboard::execute(db.as_deref(), clip);
    }
    let now = now_ms();
    let rendered = match invocation.command {
        Command::Version => to_json(&VersionReport {
            app: APP_NAME,
            version: VERSION,
        }),
        Command::Status => to_json(&status_report(now, dir.as_deref())),
        Command::Token => {
            let report = token_report_cli(now, db.as_deref(), invocation.offline);
            match invocation.format {
                OutputFormat::Csv => Ok(token_csv(&report)),
                OutputFormat::Json => to_json(&report),
            }
        }
        Command::Billing => to_json(&billing_report(now, db.as_deref())),
        Command::Metrics => {
            let history = metrics_report(now.max(0) as u64, db.as_deref(), invocation.range);
            match invocation.format {
                OutputFormat::Csv => Ok(metrics_csv(&history)),
                OutputFormat::Json => to_json(&history),
            }
        }
        Command::Network => {
            let history = network_report(now.max(0) as u64, db.as_deref(), invocation.minutes);
            match invocation.format {
                OutputFormat::Csv => Ok(network_csv(&history)),
                OutputFormat::Json => to_json(&history),
            }
        }
        Command::Ocr => unreachable!("ocr 已在上方返回"),
        Command::Clipboard => unreachable!("clipboard 已在上方返回"),
        Command::Help => unreachable!("help 已在上方返回"),
    };
    match rendered {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(err) => {
            eprintln!("yilan: 序列化失败 {err}");
            1
        }
    }
}

fn to_json<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(value)
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}
