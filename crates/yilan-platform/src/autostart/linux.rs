//! Linux：XDG autostart（`~/.config/autostart/yilan.desktop`，遵循 `$XDG_CONFIG_HOME`）。
//! 文件存在即开启，删除即关闭。

use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "yilan.desktop";

/// `~/.config/autostart/yilan.desktop`（`dirs::config_dir()` 在 Linux 上读 `$XDG_CONFIG_HOME`，缺省 `~/.config`）。
#[cfg(target_os = "linux")]
pub fn desktop_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| desktop_path_in(&dir))
}

pub fn desktop_path_in(config_dir: &Path) -> PathBuf {
    config_dir.join("autostart").join(FILE_NAME)
}

/// Desktop Entry `Exec` 值：带引号并转义保留字符；`%` 是字段码前缀，字面量写 `%%`。
/// 反斜杠按规范要求双重转义（字符串值一次 + Exec 引号内一次），所以写四个。
pub fn desktop_exec(program: &str) -> String {
    let escaped = program
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%");
    format!("\"{escaped}\"")
}

/// XDG autostart 的 `.desktop` 文本（纯函数，可单测）。
pub fn desktop_entry(program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=一览\nComment=一览开机自启动\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        desktop_exec(program)
    )
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{desktop_entry, desktop_path};
    use crate::autostart::AutostartState;
    use std::fs;

    pub fn status() -> AutostartState {
        let Some(path) = desktop_path() else {
            return AutostartState::failed("拿不到 XDG autostart 目录");
        };
        match fs::read_to_string(&path) {
            Ok(_) => AutostartState::on(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => AutostartState::off(),
            Err(err) => AutostartState::failed(format!("读取 XDG autostart 失败：{err}")),
        }
    }

    pub fn set(enabled: bool) -> AutostartState {
        let Some(path) = desktop_path() else {
            return AutostartState::failed("拿不到 XDG autostart 目录");
        };
        if !enabled {
            return match fs::remove_file(&path) {
                Ok(()) => AutostartState::off(),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => AutostartState::off(),
                Err(err) => AutostartState::failed(format!("删除 XDG autostart 失败：{err}")),
            };
        }
        let program = match std::env::current_exe() {
            Ok(path) => path.to_string_lossy().to_string(),
            Err(err) => return AutostartState::failed(format!("拿不到可执行文件路径：{err}")),
        };
        if let Some(dir) = path.parent() {
            if let Err(err) = fs::create_dir_all(dir) {
                return AutostartState::failed(format!("创建 XDG autostart 目录失败：{err}"));
            }
        }
        if let Err(err) = fs::write(&path, desktop_entry(&program)) {
            let _ = fs::remove_file(&path);
            return AutostartState::failed(format!("写 XDG autostart 失败：{err}"));
        }
        match status() {
            state if state.enabled => state,
            state => {
                let _ = fs::remove_file(&path);
                AutostartState::failed(format!(
                    "注册后读不到 XDG autostart 登记，已回滚：{}",
                    state.reason.unwrap_or_default()
                ))
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use imp::{set, status};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_contains_xdg_keys_and_enabled_flag() {
        let entry = desktop_entry("/usr/bin/yilan");
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("Type=Application\n"));
        assert!(entry.contains("Exec=\"/usr/bin/yilan\"\n"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true\n"));
        assert!(entry.contains("Terminal=false\n"));
    }

    #[test]
    fn desktop_exec_quotes_and_escapes_special_characters() {
        assert_eq!(desktop_exec("/opt/My App/yilan"), "\"/opt/My App/yilan\"");
        assert_eq!(
            desktop_exec("/opt/a$b`c%yilan"),
            "\"/opt/a\\$b\\`c%%yilan\""
        );
        assert_eq!(desktop_exec("/opt/a\"b/yilan"), "\"/opt/a\\\"b/yilan\"");
    }

    #[test]
    fn desktop_path_points_at_xdg_autostart() {
        let path = desktop_path_in(Path::new("/home/u/.config"));
        assert_eq!(
            path,
            PathBuf::from("/home/u/.config/autostart/yilan.desktop")
        );
    }
}
