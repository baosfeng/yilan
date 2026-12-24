//! 上传出口编排（M11.7）：`<config_dir>/yilan/upload.json` → 跑自定义脚本
//! → stdout 作为 URL / 结果 → 按格式写剪贴板（URL / Markdown 链接 / 本地路径）。
//!
//! 纯逻辑（配置解析、参数模板、链接格式）在 `yilan_core::snip::upload`；
//! 这里只负责进程执行（超时、stderr、退出码）与剪贴板写入，便于单测。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use yilan_core::snip::upload::{
    first_output_line, link_for, Invocation, UploadConfig, UploadCopy, UPLOAD_CONFIG_FILE,
};
use yilan_platform::clipboard::ClipboardPort;

/// 一次上传 / 复制的结果（命令层转 DTO 与 toast）。
#[derive(Clone, Debug)]
pub struct UploadResult {
    /// 脚本 stdout 的第一个非空行（path 格式时为 None）。
    pub url: Option<String>,
    /// 实际写入剪贴板的文本。
    pub copied: String,
    pub format: &'static str,
    pub path: String,
}

/// `upload.json` 的绝对路径：`<config_dir>/yilan/upload.json`。
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|directory| directory.join("yilan").join(UPLOAD_CONFIG_FILE))
}

/// 读并校验上传配置；文件不存在 / JSON 损坏 / 缺 command 都返回可展示的中文错误。
pub fn load_config() -> Result<UploadConfig, String> {
    let path = config_path().ok_or_else(|| "找不到用户配置目录".to_string())?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("未配置上传脚本（{}）：{error}", path.display()))?;
    UploadConfig::parse_json(&text)
}

/// IPC 入口：按可选 format 覆盖上传后写剪贴板。
pub fn deliver(
    port: &dyn ClipboardPort,
    image: &Path,
    format_override: Option<&str>,
) -> Result<UploadResult, String> {
    let requested = match format_override {
        Some(value) => Some(
            UploadCopy::parse(value)
                .ok_or_else(|| format!("未知的复制格式：{value}（可用 url / markdown / path）"))?,
        ),
        None => None,
    };
    // path 格式只是复制本地路径，不需要脚本配置。
    if matches!(requested, Some(UploadCopy::Path)) {
        return deliver_with(port, image, requested, None);
    }
    let config = load_config()?;
    deliver_with(port, image, requested, Some(config))
}

/// 可注入配置的入口（单测 / 面板预览用）。
pub fn deliver_with(
    port: &dyn ClipboardPort,
    image: &Path,
    format_override: Option<UploadCopy>,
    config: Option<UploadConfig>,
) -> Result<UploadResult, String> {
    if !image.is_file() {
        return Err(format!("图片文件不存在：{}", image.display()));
    }
    let format = match format_override {
        Some(format) => format,
        None => config
            .as_ref()
            .map(|config| config.format)
            .unwrap_or_default(),
    };
    let stdout = if format.needs_script() {
        let config = config.ok_or_else(|| match config_path() {
            Some(path) => format!("未配置上传脚本（{} 不存在或无法读取）", path.display()),
            None => "未配置上传脚本".to_string(),
        })?;
        let invocation = config.resolve(image)?;
        run_script(&config, &invocation)?
    } else {
        String::new()
    };
    let copied = link_for(format, image, &stdout)?;
    port.write_text(&copied)
        .map_err(|error| format!("写入剪贴板失败：{error}"))?;
    Ok(UploadResult {
        url: first_output_line(&stdout).map(str::to_string),
        copied,
        format: format.as_str(),
        path: image.to_string_lossy().into_owned(),
    })
}

/// 执行上传脚本：不经 shell、stdin 关闭、收集 stdout/stderr、超时杀子进程、非零退出报 stderr。
pub fn run_script(config: &UploadConfig, invocation: &Invocation) -> Result<String, String> {
    let mut child = Command::new(&invocation.program)
        .args(&invocation.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("启动上传脚本失败（{}）：{error}", invocation.program))?;
    let stdout_reader = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = pipe.read_to_end(&mut buffer);
            buffer
        })
    });
    let stderr_reader = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = pipe.read_to_end(&mut buffer);
            buffer
        })
    });
    let timeout_ms = config.timeout_ms.clamp(
        yilan_core::snip::upload::MIN_TIMEOUT_MS,
        yilan_core::snip::upload::MAX_TIMEOUT_MS,
    );
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("上传脚本超时（{timeout_ms}ms）"));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                return Err(format!("等待上传脚本失败：{error}"));
            }
        }
    };
    let stdout = stdout_reader
        .and_then(|handle| handle.join().ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let stderr = stderr_reader
        .and_then(|handle| handle.join().ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    if !status.success() {
        let code = status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "signal".to_string());
        let detail = stderr.trim();
        return Err(if detail.is_empty() {
            format!("上传脚本失败（退出码 {code}）")
        } else {
            format!("上传脚本失败（退出码 {code}）：{}", truncate(detail, 400))
        });
    }
    Ok(stdout)
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// 上传脚本按 /bin/sh 约定执行；Windows 上不编译这组脚本测试。
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;

    use yilan_core::snip::upload::DEFAULT_TIMEOUT_MS;
    use yilan_platform::clipboard::{ClipboardRead, SourceApp};

    #[derive(Default)]
    struct RecordingPort {
        text: Mutex<Vec<String>>,
    }

    impl ClipboardPort for RecordingPort {
        fn change_count(&self) -> Option<i64> {
            None
        }
        fn read(&self, _ignored_bundle_ids: &[String]) -> Result<ClipboardRead, String> {
            Err("测试端口不读取".to_string())
        }
        fn write_text(&self, text: &str) -> Result<(), String> {
            self.text.lock().unwrap().push(text.to_string());
            Ok(())
        }
        fn write_image(&self, _bytes: &[u8], _uti: &str) -> Result<(), String> {
            Ok(())
        }
        fn write_files(&self, _paths: &[PathBuf]) -> Result<(), String> {
            Ok(())
        }
        fn accessibility_trusted(&self) -> bool {
            false
        }
        fn synthesize_paste(&self) -> bool {
            false
        }
        fn frontmost(&self) -> Option<SourceApp> {
            None
        }
        fn activate(&self, _bundle_id: &str) -> bool {
            false
        }
        fn idle_seconds(&self) -> Option<f64> {
            None
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("yilan-upload-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn script(directory: &Path, body: &str) -> String {
        let path = directory.join("upload.sh");
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn image(directory: &Path) -> PathBuf {
        let path = directory.join("Shot One.png");
        fs::write(&path, b"not-a-real-png-but-a-file").unwrap();
        path
    }

    #[test]
    fn upload_runs_script_with_path_and_copies_stdout_url() {
        let directory = temp_dir("ok");
        let body = "#!/bin/sh\n[ \"$1\" = \"--file\" ] || { echo 'bad args' >&2; exit 4; }\ntest -f \"$2\" || exit 5\necho \"name=$4\" >&2\nprintf '\\nhttps://share.example/abc.png\\nsecond\\n'\n";
        let command = script(&directory, body);
        let config = UploadConfig {
            command,
            args: vec![
                "--file".into(),
                "{path}".into(),
                "--name".into(),
                "{filename}".into(),
            ],
            format: UploadCopy::Url,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        };
        let port = RecordingPort::default();
        let result = deliver_with(&port, &image(&directory), None, Some(config)).expect("上传成功");
        assert_eq!(result.copied, "https://share.example/abc.png");
        assert_eq!(result.url.as_deref(), Some("https://share.example/abc.png"));
        assert_eq!(result.format, "url");
        assert_eq!(
            port.text.lock().unwrap().as_slice(),
            ["https://share.example/abc.png"]
        );
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn markdown_and_path_formats_change_only_the_copied_text() {
        let directory = temp_dir("formats");
        let command = script(
            &directory,
            "#!/bin/sh\nprintf 'https://share.example/abc.png\\n'\n",
        );
        let config = UploadConfig {
            command,
            args: vec!["{path}".into()],
            format: UploadCopy::Markdown,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        };
        let image = image(&directory);
        let port = RecordingPort::default();
        let result = deliver_with(&port, &image, None, Some(config)).expect("markdown");
        assert_eq!(
            result.copied,
            "![Shot One.png](https://share.example/abc.png)"
        );
        // path 格式不跑脚本，直接复制本地路径。
        let result = deliver_with(&port, &image, Some(UploadCopy::Path), None).expect("path");
        assert_eq!(result.copied, image.to_string_lossy());
        assert!(result.url.is_none());
        assert_eq!(port.text.lock().unwrap().len(), 2);
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn failing_script_reports_exit_code_and_stderr() {
        let directory = temp_dir("fail");
        let command = script(
            &directory,
            "#!/bin/sh\necho 'boom: token rejected' >&2\nexit 3\n",
        );
        let config = UploadConfig {
            command,
            args: vec!["{path}".into()],
            format: UploadCopy::Url,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        };
        let port = RecordingPort::default();
        let error =
            deliver_with(&port, &image(&directory), None, Some(config)).expect_err("应当失败");
        assert!(error.contains("退出码 3"), "{error}");
        assert!(error.contains("boom: token rejected"), "{error}");
        assert!(port.text.lock().unwrap().is_empty(), "失败不得写剪贴板");
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn empty_stdout_and_timeout_are_errors() {
        let directory = temp_dir("empty");
        let command = script(&directory, "#!/bin/sh\nprintf '  \\n'\n");
        let config = UploadConfig {
            command,
            args: vec!["{path}".into()],
            format: UploadCopy::Url,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        };
        let port = RecordingPort::default();
        let error =
            deliver_with(&port, &image(&directory), None, Some(config)).expect_err("空输出要报错");
        assert!(error.contains("没有输出 URL"), "{error}");

        let command = script(&directory, "#!/bin/sh\nsleep 2\n");
        let config = UploadConfig {
            command,
            args: vec!["{path}".into()],
            format: UploadCopy::Url,
            timeout_ms: 100,
        };
        let error =
            deliver_with(&port, &image(&directory), None, Some(config)).expect_err("超时要报错");
        assert!(error.contains("超时"), "{error}");
        assert!(port.text.lock().unwrap().is_empty());
        let _ = fs::remove_dir_all(&directory);
    }
}
