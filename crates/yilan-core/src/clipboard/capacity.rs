//! 容量清理决策：先条数（含保留期）再容量，收藏项豁免。
//!
//! 纯函数只决定该删哪些 id，DB 删除与文件回收由调用方执行。

use std::collections::BTreeSet;

/// 一条参与清理决策的条目。
#[derive(Clone, Debug, PartialEq)]
pub struct CapacityEntry {
    pub id: String,
    pub created_at: f64,
    pub bytes: i64,
    pub pinned: bool,
}

/// 条数 + 保留期清理：过期项先删，再按创建时间从旧到新删到 max_items。
pub fn count_prune_ids(
    entries: &[CapacityEntry],
    now: f64,
    max_items: i64,
    retention_days: i64,
) -> Vec<String> {
    let mut doomed = BTreeSet::new();
    let cutoff = now - retention_days.max(0) as f64 * 86_400.0;
    for entry in entries.iter().filter(|entry| !entry.pinned) {
        if entry.created_at < cutoff {
            doomed.insert(entry.id.clone());
        }
    }

    let mut alive: Vec<&CapacityEntry> = entries.iter().filter(|entry| !entry.pinned).collect();
    alive.sort_by(|a, b| b.created_at.total_cmp(&a.created_at));
    let keep = max_items.max(0) as usize;
    for entry in alive.into_iter().skip(keep) {
        doomed.insert(entry.id.clone());
    }
    doomed.into_iter().collect()
}

/// 容量清理：0 = 不限；从最旧的非收藏项开始删到总量不超上限。
pub fn capacity_prune_ids(entries: &[CapacityEntry], max_bytes: i64) -> Vec<String> {
    if max_bytes <= 0 {
        return Vec::new();
    }
    let mut alive: Vec<&CapacityEntry> = entries.iter().filter(|entry| !entry.pinned).collect();
    let mut total: i64 = alive.iter().map(|entry| entry.bytes.max(0)).sum();
    alive.sort_by(|a, b| a.created_at.total_cmp(&b.created_at));

    let mut doomed = Vec::new();
    for entry in alive {
        if total <= max_bytes {
            break;
        }
        total -= entry.bytes.max(0);
        doomed.push(entry.id.clone());
    }
    doomed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, created_at: f64, bytes: i64, pinned: bool) -> CapacityEntry {
        CapacityEntry {
            id: id.to_string(),
            created_at,
            bytes,
            pinned,
        }
    }

    #[test]
    fn count_prune_keeps_newest_and_skips_pinned() {
        let now = 10_000_000.0;
        let entries = vec![
            entry("old", now - 100.0, 1, false),
            entry("mid", now - 50.0, 1, false),
            entry("new", now - 10.0, 1, false),
            entry("pin", now - 999.0, 1, true),
        ];
        assert_eq!(count_prune_ids(&entries, now, 2, 30), vec!["old"]);
        // 上限 0：非收藏全删，收藏保留
        assert_eq!(
            count_prune_ids(&entries, now, 0, 30),
            vec!["mid", "new", "old"]
        );
    }

    #[test]
    fn retention_prunes_expired_and_pinned_survive() {
        let now = 100.0 * 86_400.0;
        let entries = vec![
            entry("expired", now - 31.0 * 86_400.0, 1, false),
            entry("old-pin", now - 99.0 * 86_400.0, 1, true),
            entry("fresh", now - 1.0 * 86_400.0, 1, false),
        ];
        assert_eq!(count_prune_ids(&entries, now, 500, 30), vec!["expired"]);
    }

    #[test]
    fn capacity_prune_drops_oldest_until_under_limit() {
        let entries = vec![
            entry("a", 1.0, 40, false),
            entry("b", 2.0, 40, false),
            entry("c", 3.0, 40, false),
            entry("p", 0.0, 999, true),
        ];
        // 收藏项字节不计入可清理容量，所以删掉最旧的 a 后就回到 80 ≤ 100。
        assert_eq!(capacity_prune_ids(&entries, 100), vec!["a"]);
        assert_eq!(capacity_prune_ids(&entries, 0), Vec::<String>::new());
        assert_eq!(capacity_prune_ids(&entries, -5), Vec::<String>::new());
        assert!(capacity_prune_ids(&entries, 1_000).is_empty());
    }
}
