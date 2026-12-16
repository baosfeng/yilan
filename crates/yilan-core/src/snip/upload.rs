//! 上传出口纯逻辑：`upload.json` 配置、参数模板替换与剪贴板链接格式。
//!
//! 配置在 `<config_dir>/yilan/upload.json`（与 settings.json 同目录），形如：
//! `{ "command": "/path/to/upload.sh", "args": ["--file", "{path}"], "format": "url", "timeoutMs": 30000 }`。
//! 脚本超时 / 失败 / stderr 文案与进程执行在桌面层 `snip::upload`；本模块只做纯函数单测。

use std::path::Path;

use serde::{Deserialize, Serialize};

/// 配置文件文件名（相对 config_dir）。
pub const UPLOAD_CONFIG_FILE: &str = "upload.json";
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
pub const MIN_TIMEOUT_MS: u64 = 100;
pub const MAX_TIMEOUT_MS: u64 = 300_000;

/// 上传成功后写剪贴板的格式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UploadCopy {
    #[default]
    Url,
    Markdown,
    Path,
}

impl UploadCopy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Markdown => "markdown",
            Self::Path => "path",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "url" | "link" => Some(Self::Url),
            "markdown" | "md" => Some(Self::Markdown),
            "path" | "file" => Some(Self::Path),
            _ => None,
        }
    }

    /// `path` 不需要跑上传脚本（直接复制本地路径）；url / markdown 需要脚本 stdout。
    pub fn needs_script(self) -> bool {
        !matches!(self, Self::Path)
    }
}

/// 解析后的上传脚本配置。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UploadConfig {
    /// 可执行文件路径（不经 shell 解释；带空格的路径整串作为 program）。
    pub command: String,
    /// 参数模板：`{path}` 图片绝对路径、`{filename}` 文件名、`{stem}` 去扩展名文件名；
    /// 没有任何 `{path}` 时自动把图片路径追加为最后一个参数。
    pub args: Vec<String>,
    /// 成功后写剪贴板的格式（命令行可按次覆盖）。
    pub format: UploadCopy,
    pub timeout_ms: u64,
}

impl Default for UploadConfig {
    fn default() -> Self {
        Self {
            command: String::new(),
            args: Vec::new(),
            format: UploadCopy::Url,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        }
    }
}

/// 可直接交给 `std::process::Command` 的 program + argv。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub program: String,
    pub args: Vec<String>,
}

impl UploadConfig {
    /// 读 JSON 并校验（空 command / 未知字段 / 非法 timeout 都显式报错）。
    pub fn parse_json(text: &str) -> Result<Self, String> {
        let mut config: Self =
            serde_json::from_str(text).map_err(|error| format!("上传脚本配置解析失败：{error}"))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&mut self) -> Result<(), String> {
        if self.command.trim().is_empty() {
            return Err("上传脚本配置缺少 command".to_string());
        }
        self.command = self.command.trim().to_string();
        self.timeout_ms = self.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
        Ok(())
    }

    /// 参数模板替换；没有 `{path}` 占位时自动追加图片路径。
    pub fn resolve(&self, image: &Path) -> Result<Invocation, String> {
        if self.command.trim().is_empty() {
            return Err("上传脚本配置缺少 command".to_string());
        }
        let path = image.to_string_lossy();
        let filename = image
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stem = image
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut args: Vec<String> = self
            .args
            .iter()
            .map(|arg| {
                arg.replace("{path}", &path)
                    .replace("{filename}", &filename)
                    .replace("{stem}", &stem)
            })
            .collect();
        if !self.args.iter().any(|arg| arg.contains("{path}")) {
            args.push(path.into_owned());
        }
        Ok(Invocation {
            program: self.command.trim().to_string(),
            args,
        })
    }
}

/// stdout 的第一个非空行（上传脚本的 URL / 结果）。
pub fn first_output_line(stdout: &str) -> Option<&str> {
    stdout.lines().map(str::trim).find(|line| !line.is_empty())
}

/// 按格式生成剪贴板文本：URL / Markdown 图片链接 / 本地路径。
pub fn link_for(format: UploadCopy, image: &Path, stdout: &str) -> Result<String, String> {
    match format {
        UploadCopy::Path => Ok(image.to_string_lossy().into_owned()),
        UploadCopy::Url => first_output_line(stdout)
            .map(str::to_string)
            .ok_or_else(|| "上传脚本没有输出 URL / 结果".to_string()),
        UploadCopy::Markdown => {
            let url = first_output_line(stdout)
                .ok_or_else(|| "上传脚本没有输出 URL / 结果".to_string())?;
            let name = image
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "image.png".to_string());
            Ok(format!("![{name}]({url})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_with_defaults_and_rejects_bad_input() {
        let config = UploadConfig::parse_json(
            r#"{ "command": " /opt/up.sh ", "args": ["--file", "{path}"] }"#,
        )
        .expect("解析");
        assert_eq!(config.command, "/opt/up.sh");
        assert_eq!(config.format, UploadCopy::Url);
        assert_eq!(config.timeout_ms, DEFAULT_TIMEOUT_MS);
        let configured = UploadConfig::parse_json(
            r#"{ "command": "up.sh", "format": "markdown", "timeoutMs": 5 }"#,
        )
        .expect("解析");
        assert_eq!(configured.format, UploadCopy::Markdown);
        assert_eq!(configured.timeout_ms, MIN_TIMEOUT_MS);
        assert!(UploadConfig::parse_json(r#"{ "args": [] }"#).is_err());
        assert!(UploadConfig::parse_json(r#"{ "command": "x", "timeout": 1 }"#).is_err());
    }

    #[test]
    fn template_substitution_and_auto_appended_path() {
        let image = Path::new("/tmp/My Shots/Snipaste_2026-12-16.png");
        let config = UploadConfig {
            command: "/opt/up.sh".to_string(),
            args: vec![
                "--file".to_string(),
                "{path}".to_string(),
                "--name".to_string(),
                "{filename}".to_string(),
                "--stem".to_string(),
                "{stem}".to_string(),
            ],
            ..UploadConfig::default()
        };
        let invocation = config.resolve(image).expect("解析参数");
        assert_eq!(invocation.program, "/opt/up.sh");
        assert_eq!(
            invocation.args,
            vec![
                "--file",
                "/tmp/My Shots/Snipaste_2026-12-16.png",
                "--name",
                "Snipaste_2026-12-16.png",
                "--stem",
                "Snipaste_2026-12-16",
            ]
        );
        // 没有 {path} 占位：追加为最后一个参数，而不是丢掉路径。
        let bare = UploadConfig {
            command: "up".to_string(),
            args: vec!["{filename}".to_string()],
            ..UploadConfig::default()
        };
        let invocation = bare.resolve(image).expect("解析参数");
        assert_eq!(
            invocation.args,
            vec![
                "Snipaste_2026-12-16.png",
                "/tmp/My Shots/Snipaste_2026-12-16.png"
            ]
        );
        let empty = UploadConfig::default();
        assert!(empty.resolve(image).is_err());
    }

    #[test]
    fn link_formats_use_stdout_url_and_local_path() {
        let image = Path::new("/tmp/Shot.png");
        let stdout = "\n  https://share.example/a/b.png  \nsecond line\n";
        assert_eq!(
            "https://share.example/a/b.png",
            first_output_line(stdout).unwrap()
        );
        assert_eq!(
            link_for(UploadCopy::Url, image, stdout).unwrap(),
            "https://share.example/a/b.png"
        );
        assert_eq!(
            link_for(UploadCopy::Markdown, image, stdout).unwrap(),
            "![Shot.png](https://share.example/a/b.png)"
        );
        assert_eq!(
            link_for(UploadCopy::Path, image, "").unwrap(),
            "/tmp/Shot.png"
        );
        assert!(link_for(UploadCopy::Url, image, "  \n").is_err());
        assert!(link_for(UploadCopy::Markdown, image, " ").is_err());
        assert_eq!(UploadCopy::parse("Markdown"), Some(UploadCopy::Markdown));
        assert_eq!(UploadCopy::parse("bogus"), None);
        assert!(UploadCopy::Url.needs_script());
        assert!(!UploadCopy::Path.needs_script());
    }
}
