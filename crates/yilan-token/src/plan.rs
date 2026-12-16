//! 增量判定：`token_scan(path, size, mtime_ms)` 未变则整文件跳过。

use std::collections::HashMap;

use crate::discover::SessionFile;

/// 已入库的扫描标记。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanMark {
    pub size: i64,
    pub mtime_ms: i64,
}

/// 需要（重新）扫描的文件：新文件、size 或 mtime 变化、或大小非 0 但此前无记录。
pub fn plan_changes(files: &[SessionFile], known: &HashMap<String, ScanMark>) -> Vec<SessionFile> {
    files
        .iter()
        .filter(|file| {
            let key = file.path.to_string_lossy();
            match known.get(key.as_ref()) {
                Some(mark) => mark.size != file.size || mark.mtime_ms != file.mtime_ms,
                None => true,
            }
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn file(name: &str, size: i64, mtime_ms: i64) -> SessionFile {
        SessionFile {
            path: PathBuf::from(format!("/sessions/g/{name}")),
            session_id: "s1".to_string(),
            source: yilan_core::token::TokenSource::Dsh,
            cwd_hint: None,
            size,
            mtime_ms,
        }
    }

    #[test]
    fn unchanged_size_and_mtime_is_skipped() {
        let files = vec![file("session.jsonl.zstd", 100, 1_000)];
        let mut known = HashMap::new();
        known.insert(
            files[0].path.to_string_lossy().into_owned(),
            ScanMark {
                size: 100,
                mtime_ms: 1_000,
            },
        );
        assert!(plan_changes(&files, &known).is_empty());
    }

    #[test]
    fn grown_file_is_rescanned() {
        let files = vec![
            file("a.jsonl.zstd", 200, 2_000),
            file("b.jsonl.zstd", 100, 1_000),
        ];
        let mut known = HashMap::new();
        known.insert(
            files[0].path.to_string_lossy().into_owned(),
            ScanMark {
                size: 100,
                mtime_ms: 2_000,
            },
        );
        known.insert(
            files[1].path.to_string_lossy().into_owned(),
            ScanMark {
                size: 100,
                mtime_ms: 1_000,
            },
        );
        let changes = plan_changes(&files, &known);
        assert_eq!(changes.len(), 1);
        assert!(changes[0].path.ends_with("a.jsonl.zstd"));
    }

    #[test]
    fn rewritten_same_size_different_mtime_is_rescanned() {
        let files = vec![file("a.jsonl.zstd", 100, 2_000)];
        let mut known = HashMap::new();
        known.insert(
            files[0].path.to_string_lossy().into_owned(),
            ScanMark {
                size: 100,
                mtime_ms: 1_000,
            },
        );
        assert_eq!(plan_changes(&files, &known).len(), 1);
    }

    #[test]
    fn new_file_is_scanned() {
        assert_eq!(
            plan_changes(&[file("new.jsonl.zstd", 1, 1)], &HashMap::new()).len(),
            1
        );
    }
}
