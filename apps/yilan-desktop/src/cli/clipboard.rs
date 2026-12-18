//! `--cli clipboard list|search`（M16.4 · G10）：只读查询剪贴板历史。
//!
//! 口径见 docs/m16/m164-clip-extra.md §4：只读打开（不迁移、不建库）、只输出摘要、
//! secret 条目 preview 掩码；不输出任何正文 / 路径字段；不接受口令参数。

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use yilan_core::clipboard::{
    search_rows, ClipPinTo, ClipRow, ClipSortMode, SearchMode, SECRET_MASK,
};
use yilan_store::{Store, LATEST_SCHEMA_VERSION};

use super::CliError;

/// 默认返回条数。
pub const DEFAULT_LIMIT: i64 = 20;
/// `--limit` 上限。
pub const MAX_LIMIT: i64 = 500;
/// 与桌面搜索同口径的候选预筛上限。
const SEARCH_CANDIDATES: i64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipSubcommand {
    List,
    Search,
}

/// `--cli clipboard` 的参数（入口一次校验，内部不再重复解析）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipInvocation {
    pub sub: ClipSubcommand,
    pub query: Option<String>,
    pub mode: SearchMode,
    pub limit: i64,
}

/// 解析 `--cli clipboard` 之后的全部参数：第一个位置参数是 list / search。
pub fn parse(args: &[String]) -> Result<ClipInvocation, CliError> {
    let mut iter = args.iter();
    let raw = iter.next().ok_or(CliError::MissingClipboardSubcommand)?;
    let sub = match raw.as_str() {
        "list" => ClipSubcommand::List,
        "search" => ClipSubcommand::Search,
        other => return Err(CliError::InvalidClipboardSubcommand(other.to_string())),
    };
    let mut query: Option<String> = None;
    let mut mode = SearchMode::Fuzzy;
    let mut limit = DEFAULT_LIMIT;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => {}
            "--mode" if sub == ClipSubcommand::Search => {
                let value = iter
                    .next()
                    .ok_or_else(|| CliError::MissingValue("--mode".to_string()))?;
                mode = match value.as_str() {
                    "fuzzy" => SearchMode::Fuzzy,
                    "exact" => SearchMode::Exact,
                    "regex" => SearchMode::Regex,
                    other => return Err(CliError::InvalidClipboardMode(other.to_string())),
                };
            }
            "--limit" => {
                let value = iter
                    .next()
                    .ok_or_else(|| CliError::MissingValue("--limit".to_string()))?;
                limit = value
                    .parse::<i64>()
                    .ok()
                    .filter(|value| (1..=MAX_LIMIT).contains(value))
                    .ok_or_else(|| CliError::InvalidClipboardLimit(value.clone()))?;
            }
            _ if arg.starts_with("--") => return Err(CliError::ExtraArgument(arg.clone())),
            _ => {
                if sub != ClipSubcommand::Search || query.is_some() {
                    return Err(CliError::ExtraArgument(arg.clone()));
                }
                query = Some(arg.clone());
            }
        }
    }
    if sub == ClipSubcommand::Search && query.is_none() {
        return Err(CliError::MissingClipboardQuery);
    }
    Ok(ClipInvocation {
        sub,
        query,
        mode,
        limit,
    })
}

/// CLI 输出的一行摘要：不含 text / rtf / html / ocr_text / 路径等正文或敏感字段。
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct CliClipItem {
    pub id: String,
    pub kind: String,
    pub preview: String,
    pub source_app_name: Option<String>,
    pub source_bundle_id: Option<String>,
    pub created_at: f64,
    pub copy_count: i64,
    pub is_pinned: bool,
    pub is_secret: bool,
}

impl From<&ClipRow> for CliClipItem {
    fn from(row: &ClipRow) -> Self {
        Self {
            id: row.id.clone(),
            kind: row.kind.as_str().to_string(),
            preview: if row.is_secret {
                SECRET_MASK.to_string()
            } else {
                row.preview.clone()
            },
            source_app_name: row.source_app_name.clone(),
            source_bundle_id: row.source_bundle_id.clone(),
            created_at: row.created_at,
            copy_count: row.copy_count,
            is_pinned: row.is_pinned,
            is_secret: row.is_secret,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ClipError {
    /// 用法 / 查询非法 → exit 2。
    Usage(String),
    /// 运行期失败（打不开库 / schema 过旧 / 读失败）→ exit 1。
    Runtime(String),
}

/// 执行 `--cli clipboard`：输出 JSON 到 stdout，错误到 stderr；返回进程退出码。
pub fn execute(db: Option<&Path>, invocation: &ClipInvocation) -> i32 {
    match run(db, invocation) {
        Ok(items) => print_items(items),
        Err(err) => report_error(err),
    }
}

/// 已由调用方按口令打开的 Store（加密库）：复用同一查询与输出路径。
pub fn execute_with_store(store: &Store, invocation: &ClipInvocation) -> i32 {
    match run_with_store(store, invocation) {
        Ok(items) => print_items(items),
        Err(err) => report_error(err),
    }
}

fn print_items(items: Vec<CliClipItem>) -> i32 {
    match serde_json::to_string_pretty(&items) {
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

fn report_error(err: ClipError) -> i32 {
    match err {
        ClipError::Usage(message) => {
            eprintln!("{message}");
            2
        }
        ClipError::Runtime(message) => {
            eprintln!("yilan: {message}");
            1
        }
    }
}

pub(super) fn run(
    db: Option<&Path>,
    invocation: &ClipInvocation,
) -> Result<Vec<CliClipItem>, ClipError> {
    let Some(path) = db else {
        return Err(ClipError::Runtime("拿不到配置目录".to_string()));
    };
    // 文件不存在 = 还没采集过：空数组 + exit 0，不创建任何文件 / 目录。
    if !path.exists() {
        return Ok(Vec::new());
    }
    let store = Store::open_read_only(path)
        .map_err(|err| ClipError::Runtime(format!("打开只读剪贴板库失败：{err}")))?;
    run_with_store(&store, invocation)
}

/// 纯查询部分：调用方已打开 Store（明文只读 / 加密解锁后）。
fn run_with_store(
    store: &Store,
    invocation: &ClipInvocation,
) -> Result<Vec<CliClipItem>, ClipError> {
    let version = store
        .schema_version()
        .map_err(|err| ClipError::Runtime(format!("读取 schema 版本失败：{err}")))?;
    if version < LATEST_SCHEMA_VERSION {
        return Err(ClipError::Runtime(format!(
            "剪贴板库 schema 版本 v{version} 过旧（需要 v{LATEST_SCHEMA_VERSION}），请先启动一次应用完成迁移"
        )));
    }
    let rows = match invocation.sub {
        ClipSubcommand::List => store
            .list_sorted(
                None,
                None,
                None,
                None,
                None,
                ClipSortMode::LastCopiedAt,
                ClipPinTo::Top,
                invocation.limit,
                0,
            )
            .map_err(|err| ClipError::Runtime(format!("读取剪贴板列表失败：{err}")))?,
        ClipSubcommand::Search => {
            let query = invocation.query.as_deref().unwrap_or("").trim();
            if query.is_empty() {
                store
                    .list_sorted(
                        None,
                        None,
                        None,
                        None,
                        None,
                        ClipSortMode::LastCopiedAt,
                        ClipPinTo::Top,
                        invocation.limit,
                        0,
                    )
                    .map_err(|err| ClipError::Runtime(format!("读取剪贴板列表失败：{err}")))?
            } else {
                search(store, query, invocation)?
            }
        }
    };
    Ok(rows.iter().map(CliClipItem::from).collect())
}

fn search(
    store: &Store,
    query: &str,
    invocation: &ClipInvocation,
) -> Result<Vec<ClipRow>, ClipError> {
    let mut candidates = store
        .search_candidates(query, None, None, None, None, None, SEARCH_CANDIDATES)
        .map_err(|err| ClipError::Runtime(format!("搜索预筛失败：{err}")))?;
    if invocation.mode == SearchMode::Regex {
        let recent = store
            .list_sorted(
                None,
                None,
                None,
                None,
                None,
                ClipSortMode::LastCopiedAt,
                ClipPinTo::Top,
                SEARCH_CANDIDATES,
                0,
            )
            .map_err(|err| ClipError::Runtime(format!("搜索候选读取失败：{err}")))?;
        let mut known: HashSet<String> = candidates.iter().map(|row| row.id.clone()).collect();
        for row in recent {
            if known.insert(row.id.clone()) {
                candidates.push(row);
            }
        }
    }
    let rows = search_rows(query, invocation.mode, candidates)
        .map_err(|err| ClipError::Usage(err.message()))?;
    Ok(rows.into_iter().take(invocation.limit as usize).collect())
}
