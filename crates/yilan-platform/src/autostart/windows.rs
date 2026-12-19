//! Windows：`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`（写 / 删 / 读都走 reg.exe）。

/// HKCU 下的 Run 键（reg.exe 用 `HKCU\` 前缀）。
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Run 键下的值名。
pub const RUN_VALUE: &str = "Yilan";

/// Run 值数据：可执行文件全路径加引号（路径含空格时也能被正确解析）。
pub fn run_value(program: &str) -> String {
    format!("\"{}\"", program.replace('"', ""))
}

pub fn reg_add_args(program: &str) -> Vec<String> {
    vec![
        "add".into(),
        format!("HKCU\\{RUN_KEY}"),
        "/v".into(),
        RUN_VALUE.into(),
        "/t".into(),
        "REG_SZ".into(),
        "/d".into(),
        run_value(program),
        "/f".into(),
    ]
}

pub fn reg_delete_args() -> Vec<String> {
    vec![
        "delete".into(),
        format!("HKCU\\{RUN_KEY}"),
        "/v".into(),
        RUN_VALUE.into(),
        "/f".into(),
    ]
}

pub fn reg_query_args() -> Vec<String> {
    vec![
        "query".into(),
        format!("HKCU\\{RUN_KEY}"),
        "/v".into(),
        RUN_VALUE.into(),
    ]
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{reg_add_args, reg_delete_args, reg_query_args};
    use crate::autostart::AutostartState;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Output};

    /// 不弹出控制台窗口。
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn reg(args: &[String]) -> Result<Output, String> {
        Command::new("reg.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|err| format!("reg.exe 调用失败：{err}"))
    }

    fn stderr_hint(output: &Output) -> String {
        let text = String::from_utf8_lossy(&output.stderr);
        let first = text.trim().lines().next().unwrap_or("").trim();
        if first.is_empty() {
            format!("退出码 {:?}", output.status.code())
        } else {
            first.chars().take(160).collect()
        }
    }

    pub fn status() -> AutostartState {
        match reg(&reg_query_args()) {
            Ok(output) if output.status.success() => AutostartState::on(),
            // reg query 在值不存在时退出码为 1。
            Ok(output) if output.status.code() == Some(1) => AutostartState::off(),
            Ok(output) => {
                AutostartState::failed(format!("读取 Run 登记失败（{}）", stderr_hint(&output)))
            }
            Err(err) => AutostartState::failed(err),
        }
    }

    pub fn set(enabled: bool) -> AutostartState {
        if !enabled {
            return match reg(&reg_delete_args()) {
                Ok(output) => {
                    let state = status();
                    if !state.enabled && state.reason.is_none() {
                        AutostartState::off()
                    } else if output.status.success() {
                        AutostartState::failed("删除后仍读到 Run 登记")
                    } else {
                        AutostartState::failed(format!(
                            "删除 Run 登记失败（{}）",
                            stderr_hint(&output)
                        ))
                    }
                }
                Err(err) => AutostartState::failed(err),
            };
        }

        let program = match std::env::current_exe() {
            Ok(path) => path.to_string_lossy().to_string(),
            Err(err) => return AutostartState::failed(format!("拿不到可执行文件路径：{err}")),
        };
        match reg(&reg_add_args(&program)) {
            Ok(output) if output.status.success() => match status() {
                state if state.enabled => state,
                state => {
                    let _ = reg(&reg_delete_args());
                    AutostartState::failed(format!(
                        "注册后读不到 Run 登记，已回滚：{}",
                        state.reason.unwrap_or_default()
                    ))
                }
            },
            Ok(output) => {
                AutostartState::failed(format!("写入 Run 登记失败（{}）", stderr_hint(&output)))
            }
            Err(err) => AutostartState::failed(err),
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::{set, status};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_value_quotes_program_path() {
        assert_eq!(
            run_value(r"C:\Program Files\Yilan\yilan-desktop.exe"),
            "\"C:\\Program Files\\Yilan\\yilan-desktop.exe\""
        );
    }

    #[test]
    fn reg_args_target_hkcu_run_value() {
        let add = reg_add_args(r"C:\Yilan\yilan.exe");
        assert_eq!(add[0], "add");
        assert_eq!(
            add[1],
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run"
        );
        assert!(add.windows(2).any(|pair| pair == ["/v", RUN_VALUE]));
        assert!(add.windows(2).any(|pair| pair == ["/t", "REG_SZ"]));
        assert!(add
            .windows(2)
            .any(|pair| pair == ["/d", "\"C:\\Yilan\\yilan.exe\""]));
        assert_eq!(add.last().map(String::as_str), Some("/f"));

        let delete = reg_delete_args();
        assert_eq!(delete[0], "delete");
        assert!(delete.windows(2).any(|pair| pair == ["/v", RUN_VALUE]));

        let query = reg_query_args();
        assert_eq!(query[0], "query");
        assert!(query.windows(2).any(|pair| pair == ["/v", RUN_VALUE]));
    }
}
