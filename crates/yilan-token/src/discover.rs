//! 多数据源发现：DSH / Claude Code / Codex / OpenCode / Gemini CLI / GitHub Copilot CLI / OpenClaw。
//!
//! 目录契约（缺失 / 不可读一律静默跳过，不报错）：
//! - DSH：`~/.dsh/sessions/<编码 cwd>/<sessionId>/session[.vN].jsonl.zstd`
//! - Claude Code：`~/.claude/projects/**/*.jsonl`（<encoded-cwd>/<session>.jsonl，含 subagents）
//! - Codex：`~/.codex/sessions/**/*.jsonl`（YYYY/MM/DD/rollout-*.jsonl）
//! - OpenCode：`~/.local/share/opencode/storage/message/<sessionId>/*.json`；
//!   cwd 从同 storage 的 `session/**/*.json` 的 `directory` / `path.cwd` 读。
//! - Gemini CLI：`~/.gemini/tmp/**/*.{json,jsonl}`（M16.4；不要求 tmp/chats 路径段）
//! - GitHub Copilot CLI：`~/.copilot/session-state/<sessionId>/events.jsonl`（M16.4；OTEL 未接）
//! - OpenClaw：`~/.openclaw/**/*.jsonl`（含 `.jsonl.deleted.*` / `.jsonl.reset.*` 归档；SQLite 未接）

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

/// 七家来源的根目录（由 HOME 派生；不依赖平台层）。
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
    /// `~/.gemini/tmp`（M16.4；其下递归 *.json / *.jsonl）
    pub gemini: Option<PathBuf>,
    /// `~/.copilot`（M16.4；其下 session-state/ 与未接管的 otel/）
    pub copilot: Option<PathBuf>,
    /// `~/.openclaw`（M16.4；其下 agents/ 与会话 JSONL）
    pub openclaw: Option<PathBuf>,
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
        let gemini = Some(home.join(".gemini").join("tmp"));
        let copilot = Some(home.join(".copilot"));
        let openclaw = Some(home.join(".openclaw"));
        Self {
            dsh,
            claude_code,
            codex,
            opencode_storage: opencode,
            gemini,
            copilot,
            openclaw,
        }
    }

    /// 当前机器上实际存在且是目录的来源根（按 TokenSource::ALL 顺序）。
    pub fn present(&self) -> Vec<(TokenSource, PathBuf)> {
        let candidates: [(TokenSource, Option<PathBuf>); 7] = [
            (TokenSource::Dsh, self.dsh.clone()),
            (TokenSource::ClaudeCode, self.claude_code.clone()),
            (TokenSource::Codex, self.codex.clone()),
            (
                TokenSource::OpenCode,
                self.opencode_storage
                    .as_ref()
                    .map(|path| path.join("message")),
            ),
            (TokenSource::Gemini, self.gemini.clone()),
            (TokenSource::Copilot, self.copilot.clone()),
            (TokenSource::OpenClaw, self.openclaw.clone()),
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

    /// 按设置派生真正生效的来源根（索引线程与 CLI 播种共用同一口径）：
    /// - `token.source.<id>.enabled`：缺失条目按 true（M15 修正：四类默认都开，取既有行为）；false → 根置空，不发现/扫描/写入；
    /// - `token.source.<id>.rootPath`：非空时替换该来源默认根（opencode 为 storage 根，其下 message/ 与 session/）；
    /// - `harness.sessionsRootPath`：dsh 根的兼容覆盖；优先级 `token.source.dsh.rootPath` > `harness.sessionsRootPath` > 默认根。
    pub fn apply_settings(
        &self,
        token: &yilan_core::settings2::TokenSettings,
        harness: &yilan_core::settings2::HarnessSettings,
    ) -> Self {
        fn enabled(token: &yilan_core::settings2::TokenSettings, id: &str) -> bool {
            token
                .source
                .get(id)
                .map(|item| item.enabled)
                .unwrap_or(true)
        }
        fn root_or(
            token: &yilan_core::settings2::TokenSettings,
            id: &str,
            fallback: Option<PathBuf>,
        ) -> Option<PathBuf> {
            let custom = token
                .source
                .get(id)
                .map(|item| item.root_path.trim())
                .unwrap_or("");
            if custom.is_empty() {
                fallback
            } else {
                Some(PathBuf::from(custom))
            }
        }
        let harness_root = harness.sessions_root_path.trim();
        let dsh_default = if harness_root.is_empty() {
            self.dsh.clone()
        } else {
            Some(PathBuf::from(harness_root))
        };
        Self {
            dsh: enabled(token, "dsh")
                .then(|| root_or(token, "dsh", dsh_default))
                .flatten(),
            claude_code: enabled(token, "claude-code")
                .then(|| root_or(token, "claude-code", self.claude_code.clone()))
                .flatten(),
            codex: enabled(token, "codex")
                .then(|| root_or(token, "codex", self.codex.clone()))
                .flatten(),
            opencode_storage: enabled(token, "opencode")
                .then(|| root_or(token, "opencode", self.opencode_storage.clone()))
                .flatten(),
            gemini: enabled(token, "gemini")
                .then(|| root_or(token, "gemini", self.gemini.clone()))
                .flatten(),
            copilot: enabled(token, "copilot")
                .then(|| root_or(token, "copilot", self.copilot.clone()))
                .flatten(),
            openclaw: enabled(token, "openclaw")
                .then(|| root_or(token, "openclaw", self.openclaw.clone()))
                .flatten(),
        }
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

/// Gemini CLI：`<tmp>/**/*.{json,jsonl}`（≤6 层；session 兜底取文件名）。
pub fn discover_gemini(root: &Path) -> Vec<SessionFile> {
    let mut paths = Vec::new();
    collect_by_extension(root, "json", 6, &mut paths);
    collect_by_extension(root, "jsonl", 6, &mut paths);
    paths.sort();
    paths.dedup();
    let mut files = Vec::new();
    for path in paths {
        let session_id = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        push_file(&mut files, path, session_id, TokenSource::Gemini, None);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files
}

/// GitHub Copilot CLI：`<copilot>/session-state/<sessionId>/events.jsonl`（仅一层 session 目录）。
pub fn discover_copilot(root: &Path) -> Vec<SessionFile> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(root.join("session-state")) else {
        return files;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let path = dir.join("events.jsonl");
        if !path.is_file() {
            continue;
        }
        let session_id = entry.file_name().to_string_lossy().into_owned();
        push_file(&mut files, path, session_id, TokenSource::Copilot, None);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files
}

/// OpenClaw 会话文件：`<name>.jsonl` 或归档 `<name>.jsonl.deleted.*` / `.jsonl.reset.*`。
pub fn is_openclaw_session_file(name: &str) -> bool {
    let Some(index) = name.find(".jsonl") else {
        return false;
    };
    let suffix = &name[index..];
    suffix == ".jsonl"
        || suffix.starts_with(".jsonl.deleted.")
        || suffix.starts_with(".jsonl.reset.")
}

fn collect_openclaw_paths(root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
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
            collect_openclaw_paths(&path, depth - 1, out);
        } else if file_type.is_file()
            && is_openclaw_session_file(&entry.file_name().to_string_lossy())
        {
            out.push(path);
        }
    }
}

/// OpenClaw：`<openclaw>/**/*.jsonl`（≤6 层，含 deleted / reset 归档）。
pub fn discover_openclaw(root: &Path) -> Vec<SessionFile> {
    let mut paths = Vec::new();
    collect_openclaw_paths(root, 6, &mut paths);
    let mut files = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let session_id = name
            .find(".jsonl")
            .map(|index| name[..index].to_string())
            .unwrap_or(name);
        push_file(&mut files, path, session_id, TokenSource::OpenClaw, None);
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

/// 七家一起发现：目录缺失静默跳过；无任何来源根时返回空表。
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
    if let Some(root) = roots.gemini.as_deref() {
        files.extend(discover_gemini(root));
    }
    if let Some(root) = roots.copilot.as_deref() {
        files.extend(discover_copilot(root));
    }
    if let Some(root) = roots.openclaw.as_deref() {
        files.extend(discover_openclaw(root));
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
    use yilan_core::settings2::services::TokenSourceSettings;
    use yilan_core::settings2::{HarnessSettings, Normalize, TokenSettings};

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

    #[test]
    fn settings_default_enables_all_sources_and_keeps_default_roots() {
        let home = Path::new("/tmp/demo-home");
        let base = SourceRoots::from_home(home);
        let effective = base.apply_settings(&TokenSettings::default(), &HarnessSettings::default());
        // 默认四类都开，且逐个保持默认根（取 M13.4 既有四源扫描行为）。
        assert_eq!(effective, base);
        // 缺失条目也按 true：空 map / 删除某个来源条目都不应关闭该来源。
        let mut sparse = TokenSettings::default();
        sparse.source.clear();
        let effective = base.apply_settings(&sparse, &HarnessSettings::default());
        assert_eq!(effective, base, "缺失来源条目按启用处理");
    }

    #[test]
    fn settings_enable_filter_keeps_only_enabled_sources() {
        let base = SourceRoots::from_home(Path::new("/tmp/demo-home"));
        let mut token = TokenSettings::default();
        token.source.insert(
            "claude-code".into(),
            TokenSourceSettings {
                enabled: true,
                root_path: String::new(),
            },
        );
        token.source.insert(
            "codex".into(),
            TokenSourceSettings {
                enabled: false,
                root_path: "/tmp/ignored".into(),
            },
        );
        token.source.insert(
            "opencode".into(),
            TokenSourceSettings {
                enabled: true,
                root_path: "/tmp/custom-opencode".into(),
            },
        );
        let effective = base.apply_settings(&token, &HarnessSettings::default());
        assert_eq!(effective.dsh, base.dsh);
        assert_eq!(effective.claude_code, base.claude_code);
        assert_eq!(effective.codex, None, "禁用来源的 rootPath 也不应生效");
        assert_eq!(
            effective.opencode_storage,
            Some(PathBuf::from("/tmp/custom-opencode"))
        );
        token.source.get_mut("dsh").unwrap().enabled = false;
        let effective = base.apply_settings(&token, &HarnessSettings::default());
        assert_eq!(effective.dsh, None);
        assert!(effective.claude_code.is_some());
    }

    #[test]
    fn settings_root_path_overrides_and_harness_fallback_priority() {
        let base = SourceRoots::from_home(Path::new("/tmp/demo-home"));
        let harness = HarnessSettings {
            sessions_root_path: "/tmp/harness-sessions".into(),
        };
        // 只填 harness：dsh 用 harness 根；其余仍默认启用并保持默认根。
        let effective = base.apply_settings(&TokenSettings::default(), &harness);
        assert_eq!(effective.dsh, Some(PathBuf::from("/tmp/harness-sessions")));
        assert_eq!(effective.claude_code, base.claude_code);
        assert_eq!(effective.codex, base.codex);
        assert_eq!(effective.opencode_storage, base.opencode_storage);
        // 同时填 token.source.dsh.rootPath：更具体的来源键优先。
        let mut token = TokenSettings::default();
        token.source.get_mut("dsh").unwrap().root_path = "/tmp/source-dsh".into();
        let effective = base.apply_settings(&token, &harness);
        assert_eq!(effective.dsh, Some(PathBuf::from("/tmp/source-dsh")));
        // 其它来源 rootPath 覆盖默认根（claude-code / codex / opencode）。
        let mut token = TokenSettings::default();
        for (id, path) in [
            ("claude-code", "/tmp/cc"),
            ("codex", "/tmp/codex"),
            ("opencode", "/tmp/oc-storage"),
        ] {
            token.source.insert(
                id.into(),
                TokenSourceSettings {
                    enabled: true,
                    root_path: path.into(),
                },
            );
        }
        let effective = base.apply_settings(&token, &HarnessSettings::default());
        assert_eq!(effective.claude_code, Some(PathBuf::from("/tmp/cc")));
        assert_eq!(effective.codex, Some(PathBuf::from("/tmp/codex")));
        assert_eq!(
            effective.opencode_storage,
            Some(PathBuf::from("/tmp/oc-storage"))
        );
        // 空白 rootPath 经设置归一后为空 → 回落默认根。
        let mut token = TokenSettings::default();
        token.source.get_mut("dsh").unwrap().root_path = "  ".into();
        token.normalize();
        let effective = base.apply_settings(&token, &HarnessSettings::default());
        assert_eq!(effective.dsh, base.dsh);
    }

    #[test]
    fn discovers_gemini_copilot_and_openclaw_layouts() {
        let tree = temp_tree("m164");
        let home = tree.0.clone();
        // Gemini：~/.gemini/tmp 下递归 *.json 与 *.jsonl；其它扩展名忽略。
        let gemini = home.join(".gemini").join("tmp").join("proj").join("chats");
        fs::create_dir_all(&gemini).unwrap();
        fs::write(gemini.join("session-a.jsonl"), "{}").unwrap();
        fs::write(gemini.join("session-b.json"), "{}").unwrap();
        fs::write(gemini.join("notes.txt"), "x").unwrap();
        // Copilot：只认 session-state/<id>/events.jsonl；otel 与同目录其它文件不发现。
        let copilot = home.join(".copilot").join("session-state").join("sess-a");
        fs::create_dir_all(&copilot).unwrap();
        fs::write(copilot.join("events.jsonl"), "{}").unwrap();
        fs::write(copilot.join("other.jsonl"), "{}").unwrap();
        let otel = home.join(".copilot").join("otel");
        fs::create_dir_all(&otel).unwrap();
        fs::write(otel.join("trace.jsonl"), "{}").unwrap();
        // OpenClaw：*.jsonl 与 deleted / reset 归档，session id 截到第一个 .jsonl。
        let openclaw = home
            .join(".openclaw")
            .join("agents")
            .join("main")
            .join("sessions");
        fs::create_dir_all(&openclaw).unwrap();
        fs::write(openclaw.join("abc.jsonl"), "{}").unwrap();
        fs::write(
            openclaw.join("arc.jsonl.reset.2026-03-20T06-34-44.520Z"),
            "{}",
        )
        .unwrap();
        fs::write(openclaw.join("old.jsonl.deleted.1700000000000"), "{}").unwrap();
        fs::write(openclaw.join("skip.json"), "{}").unwrap();
        let roots = SourceRoots::from_home(&home);
        assert_eq!(roots.gemini, Some(home.join(".gemini").join("tmp")));
        assert_eq!(roots.copilot, Some(home.join(".copilot")));
        assert_eq!(roots.openclaw, Some(home.join(".openclaw")));
        let files = discover_all(&roots);
        let gemini_files: Vec<_> = files
            .iter()
            .filter(|file| file.source == TokenSource::Gemini)
            .collect();
        assert_eq!(gemini_files.len(), 2);
        assert!(gemini_files
            .iter()
            .any(|file| file.session_id == "session-a"));
        assert!(gemini_files
            .iter()
            .any(|file| file.session_id == "session-b"));
        let copilot_files: Vec<_> = files
            .iter()
            .filter(|file| file.source == TokenSource::Copilot)
            .collect();
        assert_eq!(copilot_files.len(), 1);
        assert_eq!(copilot_files[0].session_id, "sess-a");
        assert!(copilot_files[0]
            .path
            .ends_with("session-state/sess-a/events.jsonl"));
        let openclaw_files: Vec<_> = files
            .iter()
            .filter(|file| file.source == TokenSource::OpenClaw)
            .collect();
        assert_eq!(openclaw_files.len(), 3);
        for id in ["abc", "arc", "old"] {
            assert!(
                openclaw_files.iter().any(|file| file.session_id == id),
                "缺 openclaw 会话 {id}: {openclaw_files:?}"
            );
        }
        // 不存在的目录静默空表。
        assert!(discover_gemini(&home.join("nope")).is_empty());
        assert!(discover_copilot(&home.join("nope")).is_empty());
        assert!(discover_openclaw(&home.join("nope")).is_empty());
    }

    #[test]
    fn settings_enable_and_root_override_apply_to_new_sources() {
        let base = SourceRoots::from_home(Path::new("/tmp/demo-home"));
        let mut token = TokenSettings::default();
        token.source.insert(
            "gemini".into(),
            TokenSourceSettings {
                enabled: false,
                root_path: "/tmp/gemini-ignored".into(),
            },
        );
        token.source.insert(
            "copilot".into(),
            TokenSourceSettings {
                enabled: true,
                root_path: "/tmp/copilot-root".into(),
            },
        );
        token.source.insert(
            "openclaw".into(),
            TokenSourceSettings {
                enabled: true,
                root_path: String::new(),
            },
        );
        let effective = base.apply_settings(&token, &HarnessSettings::default());
        assert_eq!(effective.gemini, None, "禁用来源的 rootPath 不生效");
        assert_eq!(effective.copilot, Some(PathBuf::from("/tmp/copilot-root")));
        assert_eq!(effective.openclaw, base.openclaw, "空 rootPath 回落默认根");
        let defaults = base.apply_settings(&TokenSettings::default(), &HarnessSettings::default());
        assert_eq!(defaults, base, "七类默认都启用并保持默认根");
    }
}
