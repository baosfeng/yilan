//! 传输历史：只写终结态；上限 200 条、保留 90 天，超出按 `finished_at` 删最旧。

use crate::transfer::state::{Direction, TransferState};

/// 历史条数上限。
pub const HISTORY_LIMIT: usize = 200;
/// 保留天数。
pub const HISTORY_RETENTION_DAYS: i64 = 90;

/// 一条已完成/失败/取消的传输记录（契约 §4）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferRecord {
    pub id: String,
    pub direction: Direction,
    pub peer_device_id: String,
    pub peer_alias: String,
    pub files: u32,
    pub state: TransferState,
    pub bytes: u64,
    pub created_at: i64,
    pub finished_at: i64,
}

/// 只有终结态写历史（契约 §5：只写终结态）。
pub fn is_recordable(state: TransferState) -> bool {
    state.is_terminal()
}

/// 按 `finished_at` 从新到旧；同刻按 id 稳定排序。
pub fn sort_newest_first(records: &mut [TransferRecord]) {
    records.sort_by(|left, right| {
        right
            .finished_at
            .cmp(&left.finished_at)
            .then_with(|| right.id.cmp(&left.id))
    });
}

/// 最近 `count` 条（面板「最近完成」= 3 条）。
pub fn recent(records: &[TransferRecord], count: usize) -> Vec<&TransferRecord> {
    let mut ordered: Vec<&TransferRecord> = records.iter().collect();
    ordered.sort_by_key(|record| std::cmp::Reverse(record.finished_at));
    ordered.into_iter().take(count).collect()
}

/// 清理：先按保留期丢弃过期，再按上限截断最旧；返回删除条数。
pub fn prune(
    records: &mut Vec<TransferRecord>,
    now_ms: i64,
    limit: usize,
    retention_days: i64,
) -> usize {
    let before = records.len();
    let retention_ms = retention_days.max(0) * 86_400_000;
    records.retain(|record| now_ms.saturating_sub(record.finished_at) <= retention_ms);
    sort_newest_first(records);
    records.truncate(limit);
    before - records.len()
}

#[cfg(test)]
#[path = "tests/history.rs"]
mod tests;
