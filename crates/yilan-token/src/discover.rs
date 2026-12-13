//! 数据源发现：`~/.dsh/sessions/<编码 cwd>/<sessionId>/session[.vN].jsonl.zstd`。
//!
//! 目录名是编码过的 cwd，不可逆；cwd 只从文件里的 `session` 事件读。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// 一个待扫描的会话文件（含增量判定所需的 size / mtime）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFile {
    pub path: PathBuf,
    /// 目录名兜底用；文件里的 `session` 事件 id 优先。
    pub session_id: String,
    pub size: i64,
    pub mtime_ms: i64,
}

#[derive(Debug)]
pub enum DiscoverError {
    Missing(PathBuf),
    Unreadable(PathBuf, io::Error),
}

impl std::fmt::Display for DiscoverError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(path) => write!(out, "数据源目录不存在：{}", path.display()),
            Self::Unreadable(path, err) => {
                write!(out, "数据源目录不可读：{}（{err}）", path.display())
            }
        }
    }
}

impl std::error::Error for DiscoverError {}

/// 递归两层：`<root>/<编码 cwd>/<sessionId>/session*.jsonl.zstd`。
pub fn discover(root: &Path) -> Result<Vec<SessionFile>, DiscoverError> {
    if !root.is_dir() {
        return Err(DiscoverError::Missing(root.to_path_buf()));
    }
    let mut files = Vec::new();
    let groups =
        fs::read_dir(root).map_err(|err| DiscoverError::Unreadable(root.to_path_buf(), err))?;
    for group in groups.flatten() {
        let group_path = group.path();
        if !group_path.is_dir() {
            continue;
        }
        for session in fs::read_dir(&group_path).into_iter().flatten().flatten() {
            let session_path = session.path();
            if !session_path.is_dir() {
                continue;
            }
            let session_id = session_path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            for entry in fs::read_dir(&session_path).into_iter().flatten().flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !is_session_file(&name) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                files.push(SessionFile {
                    path,
                    session_id: session_id.clone(),
                    size: meta.len() as i64,
                    mtime_ms: mtime_ms(&meta),
                });
            }
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// `session.jsonl.zstd` / `session.vN.jsonl.zstd`。
pub fn is_session_file(name: &str) -> bool {
    name.starts_with("session") && name.ends_with(".jsonl.zstd")
}

fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct TempTree(PathBuf);

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_tree() -> TempTree {
        let base = std::env::temp_dir().join(format!(
            "yilan-token-discover-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        TempTree(base)
    }

    #[test]
    fn missing_root_reports_missing() {
        let path = std::env::temp_dir().join("yilan-token-no-such-dir");
        assert!(matches!(discover(&path), Err(DiscoverError::Missing(_))));
    }

    #[test]
    fn discovers_session_files_and_reads_metadata() {
        let tree = temp_tree();
        let session_dir = tree
            .0
            .join("--Users-bsfeng-IdeaProjects-look--")
            .join("sess-1");
        fs::create_dir_all(&session_dir).unwrap();
        let mut file = fs::File::create(session_dir.join("session.v4.jsonl.zstd")).unwrap();
        file.write_all(b"x").unwrap();
        fs::File::create(session_dir.join("notes.txt")).unwrap();
        let files = discover(&tree.0).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].session_id, "sess-1");
        assert_eq!(files[0].size, 1);
        assert!(files[0].path.ends_with("session.v4.jsonl.zstd"));
    }

    #[test]
    fn only_session_jsonl_zstd_counts() {
        assert!(is_session_file("session.jsonl.zstd"));
        assert!(is_session_file("session.v3.jsonl.zstd"));
        assert!(!is_session_file("session.jsonl"));
        assert!(!is_session_file("other.jsonl.zstd"));
    }
}
