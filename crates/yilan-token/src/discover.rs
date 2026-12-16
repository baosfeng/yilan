//! 多数据源发现：DSH / Claude Code / Codex / OpenCode。
//!
//! 目录契约（缺失 / 不可读一律静默跳过，不报错）：
//! - DSH：`~/.dsh/sessions/<编码 cwd>/<sessionId>/session[.vN].jsonl.zstd`
//! - Claude Code：`~/.claude/projects/**/*.jsonl`（<encoded-cwd>/<session>.jsonl，含 subagents）
//! - Codex：`~/.codex/sessions/**/*.jsonl`（YYYY/MM/DD/rollout-*.jsonl）
//! - OpenCode：`~/.local/share/opencode/storage/message/<sessionId>/*.json`；
//!   cwd 从同 storage 的 `session/**/*.json` 的 `directory` / `path.cwd` 读。

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use yilan_core::token::TokenSource;

/// 一个待扫描的会话文件（含增量判定所需的 size / mtime）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFile {
    pub path: PathBuf,
    /// 目录名 / 文件名兜底；文件内首行或事件里的 id 优先。
    pub session_id: String,
    pub source: TokenSource,
    pub size: i64,
    pub mtime_ms: i64,
    /// 文件内没有 cwd 的来源（OpenCode）在发现阶段从 session JSON 预取。
    pub cwd_hint: Option<String>,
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

/// 四家来源的根目录（由 HOME 派生；不依赖平台层）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceRoots {
    /// `~/.dsh/sessions`
    pub dsh: Option<PathBuf>,
    /// `~/.claude/projects`
    pub claude_code: Option<PathBuf>,
    /// `~/.codex/sessions`
    pub codex: Option<PathBuf>,
    /// `~/.local/share/opencode/storage`（message/ 与 session/ 的父目录）
    pub opencode_storage: Option<PathBuf>,
}

impl SourceRoots {
    pub fn from_home(home: &Path) -> Self {
        let dsh = Some(home.join(".dsh").join("sessions"));
        let claude_code = Some(home.join(".claude").join("projects"));
        let codex = Some(home.join(".codex").join("sessions"));
        // 纯函数：只由 home 派生。XDG_DATA_HOME 覆盖放在 index::roots_from_env（读进程环境那层）。
        let opencode = Some(
            home.join(".local")
                .join("share")
                .join("opencode")
                .join("storage"),
        );
        Self {
            dsh,
            claude_code,
            codex,
            opencode_storage: opencode,
        }
    }

    /// 当前机器上实际存在且是目录的来源根（按 TokenSource::ALL 顺序）。
    pub fn present(&self) -> Vec<(TokenSource, PathBuf)> {
        let candidates: [(TokenSource, Option<PathBuf>); 4] = [
            (TokenSource::Dsh, self.dsh.clone()),
            (TokenSource::ClaudeCode, self.claude_code.clone()),
            (TokenSource::Codex, self.codex.clone()),
            (
                TokenSource::OpenCode,
                self.opencode_storage
                    .as_ref()
                    .map(|path| path.join("message")),
            ),
        ];
        let mut found = Vec::new();
        for (source, path) in candidates {
            if let Some(path) = path.filter(|path| path.is_dir()) {
                found.push((source, path));
            }
        }
        found
    }

    pub fn any_present(&self) -> bool {
        !self.present().is_empty()
    }
}

/// 递归收集指定扩展名的文件（最多 6 层，避免异常目录树）。
fn collect_by_extension(root: &Path, extension: &str, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_by_extension(&path, extension, depth - 1, out);
        } else if file_type.is_file()
            && path.extension().and_then(|ext| ext.to_str()) == Some(extension)
        {
            out.push(path);
        }
    }
}

fn push_file(
    files: &mut Vec<SessionFile>,
    path: PathBuf,
    session_id: String,
    source: TokenSource,
    cwd_hint: Option<String>,
) {
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    if !meta.is_file() {
        return;
    }
    files.push(SessionFile {
        path,
        session_id,
        source,
        size: meta.len() as i64,
        mtime_ms: mtime_ms(&meta),
        cwd_hint,
    });
}

/// 递归两层：`<root>/<编码 cwd>/<sessionId>/session*.jsonl.zstd`（DSH）。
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
                push_file(&mut files, path, session_id.clone(), TokenSource::Dsh, None);
            }
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// Claude Code：`<projects>/**/*.jsonl`，session 兜底取文件名（无扩展名）。
pub fn discover_claude(root: &Path) -> Vec<SessionFile> {
    let mut paths = Vec::new();
    collect_by_extension(root, "jsonl", 6, &mut paths);
    let mut files = Vec::new();
    for path in paths {
        let session_id = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        push_file(&mut files, path, session_id, TokenSource::ClaudeCode, None);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files
}

/// Codex：`<sessions>/**/*.jsonl`。
pub fn discover_codex(root: &Path) -> Vec<SessionFile> {
    let mut paths = Vec::new();
    collect_by_extension(root, "jsonl", 6, &mut paths);
    let mut files = Vec::new();
    for path in paths {
        let session_id = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        push_file(&mut files, path, session_id, TokenSource::Codex, None);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files
}

/// OpenCode：`<storage>/message/<sessionId>/*.json`，cwd 从 `session/**/*.json` 预取。
pub fn discover_opencode(storage: &Path) -> Vec<SessionFile> {
    let session_cwds = opencode_session_cwds(&storage.join("session"));
    let mut paths = Vec::new();
    collect_by_extension(&storage.join("message"), "json", 4, &mut paths);
    let mut files = Vec::new();
    for path in paths {
        let session_id = path
            .parent()
            .and_then(|dir| dir.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let cwd_hint = session_cwds.get(&session_id).cloned();
        push_file(
            &mut files,
            path,
            session_id,
            TokenSource::OpenCode,
            cwd_hint,
        );
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files
}

/// 读 `storage/session/**/*.json`：session id → directory（兼容 `directory` 与 `path.cwd`）。
fn opencode_session_cwds(root: &Path) -> HashMap<String, String> {
    let mut paths = Vec::new();
    collect_by_extension(root, "json", 4, &mut paths);
    let mut map = HashMap::new();
    for path in paths {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(id) = value
            .get("id")
            .and_then(|item| item.as_str())
            .map(str::trim)
        else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        let cwd = value
            .get("directory")
            .and_then(|item| item.as_str())
            .or_else(|| {
                value
                    .get("path")
                    .and_then(|path| path.get("cwd").or_else(|| path.get("root")))
                    .and_then(|item| item.as_str())
            })
            .map(str::trim)
            .filter(|cwd| !cwd.is_empty());
        if let Some(cwd) = cwd {
            map.insert(id.to_string(), cwd.to_string());
        }
    }
    map
}

/// 四家一起发现：目录缺失静默跳过；无任何来源根时返回空表。
pub fn discover_all(roots: &SourceRoots) -> Vec<SessionFile> {
    let mut files = Vec::new();
    if let Some(root) = roots.dsh.as_deref() {
        if let Ok(found) = discover(root) {
            files.extend(found);
        }
    }
    if let Some(root) = roots.claude_code.as_deref() {
        files.extend(discover_claude(root));
    }
    if let Some(root) = roots.codex.as_deref() {
        files.extend(discover_codex(root));
    }
    if let Some(storage) = roots.opencode_storage.as_deref() {
        files.extend(discover_opencode(storage));
    }
    files.sort_by(|left, right| {
        left.source
            .as_str()
            .cmp(right.source.as_str())
            .then_with(|| left.path.cmp(&right.path))
    });
    files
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

    fn temp_tree(tag: &str) -> TempTree {
        let nanos = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "yilan-token-discover-{tag}-{}-{nanos}",
            std::process::id()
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
        let tree = temp_tree("dsh");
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
        assert_eq!(files[0].source, TokenSource::Dsh);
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

    #[test]
    fn claude_and_codex_layouts_are_discovered_recursively() {
        let tree = temp_tree("plain");
        let claude_dir = tree.0.join("projects").join("-Users-demo-look");
        fs::create_dir_all(claude_dir.join("cc-sess-1").join("subagents")).unwrap();
        fs::write(claude_dir.join("cc-sess-1.jsonl"), "{}").unwrap();
        fs::write(
            claude_dir
                .join("cc-sess-1")
                .join("subagents")
                .join("agent-a.jsonl"),
            "{}",
        )
        .unwrap();
        fs::write(claude_dir.join("notes.json"), "{}").unwrap();
        let codex_dir = tree.0.join("sessions").join("2026").join("12").join("13");
        fs::create_dir_all(&codex_dir).unwrap();
        fs::write(
            codex_dir.join("rollout-2026-12-13T10-00-00-abc.jsonl"),
            "{}",
        )
        .unwrap();
        let claude = discover_claude(&tree.0.join("projects"));
        assert_eq!(claude.len(), 2);
        assert!(claude
            .iter()
            .all(|file| file.source == TokenSource::ClaudeCode));
        assert!(claude.iter().any(|file| file.session_id == "cc-sess-1"));
        assert!(claude.iter().any(|file| file.session_id == "agent-a"));
        let codex = discover_codex(&tree.0.join("sessions"));
        assert_eq!(codex.len(), 1);
        assert_eq!(codex[0].source, TokenSource::Codex);
        // 不存在的目录静默空表。
        assert!(discover_claude(&tree.0.join("nope")).is_empty());
        assert!(discover_codex(&tree.0.join("nope")).is_empty());
    }

    #[test]
    fn opencode_messages_take_cwd_from_session_json() {
        let tree = temp_tree("opencode");
        let storage = tree.0.clone();
        fs::create_dir_all(storage.join("message").join("ses_1")).unwrap();
        fs::write(
            storage.join("message").join("ses_1").join("msg_a.json"),
            "{}",
        )
        .unwrap();
        fs::write(
            storage.join("message").join("ses_1").join("msg_b.json"),
            "{}",
        )
        .unwrap();
        fs::create_dir_all(storage.join("message").join("ses_2")).unwrap();
        fs::write(
            storage.join("message").join("ses_2").join("msg_c.json"),
            "{}",
        )
        .unwrap();
        fs::create_dir_all(storage.join("session").join("proj_1")).unwrap();
        fs::write(
            storage.join("session").join("proj_1").join("ses_1.json"),
            r#"{"id":"ses_1","directory":"/Users/demo/web"}"#,
        )
        .unwrap();
        fs::write(
            storage.join("session").join("ses_2.json"),
            r#"{"id":"ses_2","path":{"cwd":"/Users/demo/api"}}"#,
        )
        .unwrap();
        let files = discover_opencode(&storage);
        assert_eq!(files.len(), 3);
        assert!(files
            .iter()
            .all(|file| file.source == TokenSource::OpenCode));
        assert_eq!(
            files
                .iter()
                .filter(|file| file.session_id == "ses_1")
                .count(),
            2
        );
        let ses1 = files
            .iter()
            .find(|file| file.session_id == "ses_1")
            .unwrap();
        assert_eq!(ses1.cwd_hint.as_deref(), Some("/Users/demo/web"));
        let ses2 = files
            .iter()
            .find(|file| file.session_id == "ses_2")
            .unwrap();
        assert_eq!(ses2.cwd_hint.as_deref(), Some("/Users/demo/api"));
    }

    #[test]
    fn discover_all_skips_missing_roots_silently_and_merges_sources() {
        let tree = temp_tree("all");
        let home = tree.0.clone();
        let roots = SourceRoots::from_home(&home);
        assert!(!roots.any_present(), "空 HOME 不应有来源根");
        assert!(discover_all(&roots).is_empty());
        let claude = home.join(".claude").join("projects").join("p");
        fs::create_dir_all(&claude).unwrap();
        fs::write(claude.join("cc-1.jsonl"), "{}").unwrap();
        let codex = home.join(".codex").join("sessions").join("2026");
        fs::create_dir_all(&codex).unwrap();
        fs::write(codex.join("rollout-1.jsonl"), "{}").unwrap();
        let roots = SourceRoots::from_home(&home);
        assert!(roots.any_present());
        let files = discover_all(&roots);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].source, TokenSource::ClaudeCode);
        assert_eq!(files[1].source, TokenSource::Codex);
    }
}
