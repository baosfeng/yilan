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

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use yilan_core::metrics::HistoryRange;
use yilan_platform::paths;
use yilan_store::Store;

pub use metrics::*;
pub use network::*;
pub use report::*;

pub const APP_NAME: &str = "yilan";
/// 版本来自 workspace（`version.env` → `Cargo.toml` → 编译期常量），不另存一份。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 子命令白名单：只在这里登记，未知命令直接报错。
pub const COMMANDS: [&str; 9] = [
    "status",
    "token",
    "billing",
    "version",
    "ocr",
    "metrics",
    "network",
    "clipboard",
    "autostart",
];

pub const USAGE: &str = "用法：yilan-desktop --cli <status|token|billing|version|ocr|metrics|network|clipboard|autostart> [--json|--csv]\n      yilan-desktop --cli token [--offline] [--json|--csv]\n      yilan-desktop --cli ocr [--privacy] <png>\n      yilan-desktop --cli metrics [--range <1h|6h|24h|7d>] [--json|--csv]\n      yilan-desktop --cli network [--minutes <1-60>] [--json|--csv]\n      yilan-desktop --cli clipboard list [--json] [--limit N]\n      yilan-desktop --cli clipboard search <query> [--json] [--mode fuzzy|exact|regex] [--limit N]\n      yilan-desktop --cli autostart [on|off]";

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
    Autostart,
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
            "autostart" => Some(Self::Autostart),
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
            Self::Autostart => "autostart",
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
            _ if command == Command::Ocr
                || command == Command::Clipboard
                || command == Command::Autostart =>
            {
                args.push(arg)
            }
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
    // 自启：查询走 `autostart`，切换走 `autostart on|off`（与设置页同一套平台实现）。
    if invocation.command == Command::Autostart {
        let state = match invocation.args.first().map(String::as_str) {
            None => yilan_platform::autostart::status(),
            Some("on") => yilan_platform::autostart::set(true),
            Some("off") => yilan_platform::autostart::set(false),
            Some(other) => {
                eprintln!("yilan: 未知 autostart 参数 `{other}`（只接受 on / off）");
                return 2;
            }
        };
        let report = serde_json::json!({ "enabled": state.enabled, "reason": state.reason });
        return match to_json(&report) {
            Ok(text) => {
                println!("{text}");
                0
            }
            Err(err) => {
                eprintln!("yilan: 序列化失败 {err}");
                1
            }
        };
    }
    // `ocr` 自己序列化（文本块 / 隐私候选两种载荷），不走下面的 report 分支；
    // `--json` / `--csv` 对它都按 JSON 输出，与其它子命令的默认形态一致。
    if invocation.command == Command::Ocr {
        return ocr::execute(&invocation.args);
    }
    let dir = config_dir();
    let db = dir.as_deref().map(|dir| dir.join(paths::CLIPBOARD_DB));
    let now = now_ms();
    let is_encrypted = db
        .as_deref()
        .is_some_and(yilan_store::cipher::is_encrypted_db);
    if invocation.command == Command::Clipboard {
        let Some(clip) = invocation.clip.as_ref() else {
            return 2;
        };
        if is_encrypted {
            match open_cli_store(db.as_deref()) {
                Ok(Some(store)) => return clipboard::execute_with_store(&store, clip),
                Ok(None) => {}
                Err(message) => {
                    eprintln!("yilan: {message}");
                    return 1;
                }
            }
        }
        return clipboard::execute(db.as_deref(), clip);
    }
    // 加密库（G9-B）：token / billing / metrics / network 要读库，需要 YILAN_CLIP_PASSCODE；缺失 / 错误直接拒绝。
    // network 的明文库仍走原只读打开（不迁移、不改库）；clipboard 明文库仍走只读打开（见上）。
    let opened = match invocation.command {
        Command::Token | Command::Billing | Command::Metrics => {
            match open_cli_store(db.as_deref()) {
                Ok(store) => store,
                Err(message) => {
                    eprintln!("yilan: {message}");
                    return 1;
                }
            }
        }
        Command::Network if is_encrypted => match open_cli_store(db.as_deref()) {
            Ok(store) => store,
            Err(message) => {
                eprintln!("yilan: {message}");
                return 1;
            }
        },
        _ => None,
    };
    let rendered = match invocation.command {
        Command::Version => to_json(&VersionReport {
            app: APP_NAME,
            version: VERSION,
        }),
        Command::Status => to_json(&status_report(now, dir.as_deref())),
        Command::Token => {
            let report = token_report_cli_with_store(
                now,
                db.as_deref(),
                invocation.offline,
                opened.as_ref(),
            );
            match invocation.format {
                OutputFormat::Csv => Ok(token_csv(&report)),
                OutputFormat::Json => to_json(&report),
            }
        }
        Command::Billing => to_json(&billing_report_with_store(
            now,
            db.as_deref(),
            opened.as_ref(),
        )),
        Command::Metrics => {
            let history =
                metrics_report_with_store(now.max(0) as u64, opened.as_ref(), invocation.range);
            match invocation.format {
                OutputFormat::Csv => Ok(metrics_csv(&history)),
                OutputFormat::Json => to_json(&history),
            }
        }
        Command::Network => {
            let history = match opened.as_ref() {
                Some(store) => {
                    network_report_with_store(store, now.max(0) as u64, invocation.minutes)
                }
                None => network_report(now.max(0) as u64, db.as_deref(), invocation.minutes),
            };
            match invocation.format {
                OutputFormat::Csv => Ok(network_csv(&history)),
                OutputFormat::Json => to_json(&history),
            }
        }
        Command::Ocr => unreachable!("ocr 已在上方返回"),
        Command::Clipboard => unreachable!("clipboard 已在上方返回"),
        Command::Autostart => unreachable!("autostart 已在上方返回"),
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

/// CLI 打开剪贴板库：明文直接开；加密库要求 `YILAN_CLIP_PASSCODE`（缺失 / 口令错给中文原因）。
fn open_cli_store(db: Option<&Path>) -> Result<Option<Store>, String> {
    let lock_path = paths::clipboard_lock_path();
    let passcode = std::env::var("YILAN_CLIP_PASSCODE").unwrap_or_default();
    open_cli_store_from(db, lock_path.as_deref(), &passcode)
}

/// 可单测入口：口令与口令文件路径由调用方给（环境变量读取在 `open_cli_store`）。
fn open_cli_store_from(
    db: Option<&Path>,
    lock_path: Option<&Path>,
    passcode: &str,
) -> Result<Option<Store>, String> {
    let Some(path) = db.filter(|path| path.is_file()) else {
        return Ok(None);
    };
    if !yilan_store::cipher::is_encrypted_db(path) {
        return Store::open(path)
            .map(Some)
            .map_err(|err| format!("打开剪贴板数据库失败：{err}"));
    }
    if passcode.is_empty() {
        return Err("剪贴板数据库已加密：请设置环境变量 YILAN_CLIP_PASSCODE 后重试".to_string());
    }
    let lock_path =
        lock_path.ok_or_else(|| "拿不到口令文件路径，无法解锁剪贴板数据库".to_string())?;
    let key = yilan_store::lock::PasscodeStore::new(lock_path)
        .unlock(passcode)
        .map_err(|err| format!("读取口令文件失败：{err}"))?
        .ok_or_else(|| "口令错误：无法解锁已加密的剪贴板数据库".to_string())?;
    Store::open_encrypted(path, key.db())
        .map(Some)
        .map_err(|err| format!("打开加密剪贴板数据库失败：{err}"))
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
