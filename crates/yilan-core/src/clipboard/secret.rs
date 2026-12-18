//! 敏感内容掩码（M16.4 · G8）：纯逻辑口径。
//!
//! 掩码只影响展示与下发；库内明文不变，复制 / 粘贴仍由后端按 id 取原文。

/// 掩码占位文案（卡片 / 详情 / 搜索命中统一）。
pub const SECRET_MASK: &str = "•••••• 已隐藏";
/// 显式「显示」后的自动回掩码时间（毫秒）；UI 计时器与后端纯函数共用同一口径。
pub const REVEAL_MS: u64 = 30_000;

/// 掩码后的 preview：任何原文都不下发。
pub fn masked_preview() -> String {
    SECRET_MASK.to_string()
}

/// 显示态是否到期：`now_ms - revealed_at_ms >= 30s`（时钟回拨按未到期处理）。
pub fn reveal_expired(revealed_at_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(revealed_at_ms) >= REVEAL_MS
}

/// 导出策略：默认跳过敏感条目；只有显式包含才导出。
pub fn include_in_export(is_secret: bool, include_secret: bool) -> bool {
    !is_secret || include_secret
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_is_fixed_copy() {
        assert_eq!(masked_preview(), "•••••• 已隐藏");
        assert_eq!(SECRET_MASK.chars().count(), 10);
    }

    #[test]
    fn reveal_expires_after_thirty_seconds() {
        assert!(!reveal_expired(1_000, 1_000));
        assert!(!reveal_expired(1_000, 1_000 + REVEAL_MS - 1));
        assert!(reveal_expired(1_000, 1_000 + REVEAL_MS));
        // 时钟回拨按未到期处理。
        assert!(!reveal_expired(5_000, 1_000));
    }

    #[test]
    fn export_skips_secret_unless_explicit() {
        assert!(include_in_export(false, false));
        assert!(include_in_export(false, true));
        assert!(!include_in_export(true, false));
        assert!(include_in_export(true, true));
    }
}
