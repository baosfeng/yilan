//! `--cli ocr`：对一张本地图片跑 Vision 识别，输出文本块或隐私打码候选（JSON）。
//!
//! 不建窗口、不进事件循环；结果写 stdout，错误写 stderr。
//! 与其它子命令一致：默认 JSON，`--json` / `--csv` 都按 JSON 输出。

use std::path::PathBuf;

use serde::Serialize;
use yilan_core::ocr::privacy::counts;
use yilan_core::ocr::{Candidate, CategoryCounts, TextBlock};
use yilan_platform::ocr as engine;

use super::{to_json, APP_NAME, VERSION};

/// 子命令参数：`ocr [--privacy] <png>`（flag 与路径顺序不限）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrArgs {
    pub path: PathBuf,
    /// 只输出隐私打码候选。
    pub privacy: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OcrArgError {
    /// 没有给图片路径。
    MissingPath,
    /// 给了两个及以上路径。
    MultiplePaths(String),
    /// 不认识的 flag。
    UnknownFlag(String),
}

impl OcrArgError {
    /// 用法错误统一退出码 2（与运行期失败 = 1 区分）。
    pub fn exit_code(&self) -> i32 {
        2
    }

    pub fn message(&self) -> String {
        let head = match self {
            Self::MissingPath => "ocr 缺少图片路径".to_string(),
            Self::MultiplePaths(extra) => format!("ocr 只接受一个图片路径，多余：`{extra}`"),
            Self::UnknownFlag(flag) => format!("ocr 未知参数 `{flag}`"),
        };
        format!("{head}\n用法：yilan-desktop --cli ocr [--privacy] <png>")
    }
}

/// 解析 ocr 自己的参数（`--json` / `--csv` 已在 `cli::finish` 里消化成 `OutputFormat`）。
pub fn parse(args: &[String]) -> Result<OcrArgs, OcrArgError> {
    let mut path: Option<PathBuf> = None;
    let mut privacy = false;
    for raw in args {
        match raw.as_str() {
            "--privacy" => privacy = true,
            flag if flag.starts_with("--") => {
                return Err(OcrArgError::UnknownFlag(flag.to_string()));
            }
            _ => {
                if path.is_some() {
                    return Err(OcrArgError::MultiplePaths(raw.clone()));
                }
                path = Some(PathBuf::from(raw));
            }
        }
    }
    let path = path.ok_or(OcrArgError::MissingPath)?;
    Ok(OcrArgs { path, privacy })
}

#[derive(Serialize)]
struct OcrReport {
    app: &'static str,
    version: &'static str,
    source: String,
    width: u32,
    height: u32,
    block_count: usize,
    blocks: Vec<TextBlock>,
    text: String,
}

#[derive(Serialize)]
struct PrivacyReport {
    app: &'static str,
    version: &'static str,
    source: String,
    width: u32,
    height: u32,
    block_count: usize,
    candidate_count: usize,
    counts: CategoryCounts,
    candidates: Vec<Candidate>,
    text: String,
}

/// 执行 `--cli ocr`，返回进程退出码（0 成功 / 1 运行期失败 / 2 用法错误）。
pub fn execute(args: &[String]) -> i32 {
    let parsed = match parse(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("yilan: {}", error.message());
            return error.exit_code();
        }
    };
    let output = match engine::recognize_png(&parsed.path) {
        Ok(output) => output,
        Err(error) => {
            eprintln!("yilan: {error}");
            return 1;
        }
    };
    let source = parsed.path.display().to_string();
    let rendered = if parsed.privacy {
        let candidates = output.privacy_candidates();
        to_json(&PrivacyReport {
            app: APP_NAME,
            version: VERSION,
            source,
            width: output.width,
            height: output.height,
            block_count: output.blocks.len(),
            candidate_count: candidates.len(),
            counts: counts(&candidates),
            candidates,
            text: output.text,
        })
    } else {
        to_json(&OcrReport {
            app: APP_NAME,
            version: VERSION,
            source,
            width: output.width,
            height: output.height,
            block_count: output.blocks.len(),
            blocks: output.blocks,
            text: output.text,
        })
    };
    match rendered {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(error) => {
            eprintln!("yilan: 序列化失败 {error}");
            1
        }
    }
}
