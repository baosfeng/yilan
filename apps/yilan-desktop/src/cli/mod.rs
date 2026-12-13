//! `--cli <command>`：一次性命令行入口（状态 / Token / 额度 / 版本）。
//!
//! 规则：不建窗口、不启动 Tauri 事件循环、结果写 stdout 后由调用方退出。
//! 数据只读本地 JSON 与 SQLite 缓存；读不到时对应字段为 `null`，不伪造 0。

mod report;
#[cfg(test)]
mod tests;

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use yilan_platform::paths;

pub use report::*;

pub const APP_NAME: &str = "yilan";
/// 版本来自 workspace（`version.env` → `Cargo.toml` → 编译期常量），不另存一份。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 子命令白名单：只在这里登记，未知命令直接报错。
pub const COMMANDS: [&str; 4] = ["status", "token", "billing", "version"];

pub const USAGE: &str = "用法：yilan-desktop --cli <status|token|billing|version>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Status,
    Token,
    Billing,
    Version,
    Help,
}

impl Command {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "token" => Some(Self::Token),
            "billing" => Some(Self::Billing),
            "version" => Some(Self::Version),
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
            Self::Help => "help",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliError {
    MissingCommand,
    UnknownCommand(String),
    ExtraArgument(String),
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
    if let Some(extra) = rest.next() {
        return Err(CliError::ExtraArgument(extra));
    }
    Ok(Some(Invocation { command }))
}

/// 执行一个子命令，返回进程退出码；输出只走 stdout / stderr。
pub fn execute(invocation: Invocation) -> i32 {
    if invocation.command == Command::Help {
        println!("{USAGE}");
        return 0;
    }
    let now = now_ms();
    let dir = config_dir();
    let db = dir.as_deref().map(|dir| dir.join(paths::CLIPBOARD_DB));
    let rendered = match invocation.command {
        Command::Version => to_json(&VersionReport {
            app: APP_NAME,
            version: VERSION,
        }),
        Command::Status => to_json(&status_report(now, dir.as_deref())),
        Command::Token => to_json(&token_report(now, db.as_deref())),
        Command::Billing => to_json(&billing_report(now, db.as_deref())),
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
