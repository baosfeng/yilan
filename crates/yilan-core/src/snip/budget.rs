//! 剪贴板体积预算：2x PNG → 1x PNG → JPEG 0.85 依次降级。
//!
//! 这里只出「用哪一档、多大」的决策；实际编码在平台层。

use crate::snip::format::SnipFormat;

/// 剪贴板单图预算（契约 §1.8）。
pub const PASTEBOARD_BUDGET_BYTES: usize = 1024 * 1024;
/// 最后一档 JPEG 的质量。
pub const JPEG_BUDGET_QUALITY: f64 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetTier {
    Png2x,
    Png1x,
    Jpeg085,
}

impl BudgetTier {
    pub const ORDER: [Self; 3] = [Self::Png2x, Self::Png1x, Self::Jpeg085];

    pub fn label(self) -> &'static str {
        match self {
            Self::Png2x => "2x PNG",
            Self::Png1x => "1x PNG",
            Self::Jpeg085 => "JPEG 0.85",
        }
    }

    pub fn format(self) -> SnipFormat {
        match self {
            Self::Png2x | Self::Png1x => SnipFormat::Png,
            Self::Jpeg085 => SnipFormat::Jpeg,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasteboardChoice {
    pub tier: BudgetTier,
    pub bytes: usize,
    /// 三档全部超预算时仍返回最后一档，由调用方决定是否照用。
    pub over_budget: bool,
}

/// 依次探测三档编码体积：第一档不超预算即选用；全超则取最小的一档并标记 over_budget。
/// 全部编码失败返回 None。
pub fn decide(
    mut probe: impl FnMut(BudgetTier) -> Option<usize>,
    budget: usize,
) -> Option<PasteboardChoice> {
    let mut smallest: Option<(BudgetTier, usize)> = None;
    for tier in BudgetTier::ORDER {
        let Some(bytes) = probe(tier) else {
            continue;
        };
        if bytes <= budget {
            return Some(PasteboardChoice {
                tier,
                bytes,
                over_budget: false,
            });
        }
        if smallest.is_none_or(|(_, current)| bytes < current) {
            smallest = Some((tier, bytes));
        }
    }
    smallest.map(|(tier, bytes)| PasteboardChoice {
        tier,
        bytes,
        over_budget: true,
    })
}

/// 三档体积已知时的便捷入口（顺序与 ORDER 一致）。
pub fn decide_from_sizes(sizes: [Option<usize>; 3], budget: usize) -> Option<PasteboardChoice> {
    let mut index = 0;
    decide(
        move |_| {
            let value = sizes[index];
            index += 1;
            value
        },
        budget,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_tier_within_budget_wins() {
        let choice = decide_from_sizes(
            [Some(900_000), Some(400_000), Some(200_000)],
            PASTEBOARD_BUDGET_BYTES,
        )
        .unwrap();
        assert_eq!(choice.tier, BudgetTier::Png2x);
        assert_eq!(choice.bytes, 900_000);
        assert!(!choice.over_budget);
    }

    #[test]
    fn falls_back_to_one_x_then_jpeg() {
        let choice = decide_from_sizes(
            [Some(2_000_000), Some(800_000), Some(120_000)],
            PASTEBOARD_BUDGET_BYTES,
        )
        .unwrap();
        assert_eq!(choice.tier, BudgetTier::Png1x);

        let choice = decide_from_sizes(
            [Some(2_000_000), Some(1_500_000), Some(300_000)],
            PASTEBOARD_BUDGET_BYTES,
        )
        .unwrap();
        assert_eq!(choice.tier, BudgetTier::Jpeg085);
        assert_eq!(choice.tier.format(), SnipFormat::Jpeg);
    }

    #[test]
    fn budget_boundary_is_inclusive() {
        let choice = decide_from_sizes(
            [Some(PASTEBOARD_BUDGET_BYTES), None, None],
            PASTEBOARD_BUDGET_BYTES,
        )
        .unwrap();
        assert_eq!(choice.tier, BudgetTier::Png2x);
        assert!(!choice.over_budget);
    }

    #[test]
    fn all_over_budget_returns_smallest_flagged() {
        let choice = decide_from_sizes(
            [Some(5_000_000), Some(3_000_000), Some(2_000_000)],
            PASTEBOARD_BUDGET_BYTES,
        )
        .unwrap();
        assert_eq!(choice.tier, BudgetTier::Jpeg085);
        assert_eq!(choice.bytes, 2_000_000);
        assert!(choice.over_budget);
    }

    #[test]
    fn failed_encodings_are_skipped_in_order() {
        let mut seen = Vec::new();
        let choice = decide(
            |tier| {
                seen.push(tier);
                match tier {
                    BudgetTier::Png2x => None,
                    BudgetTier::Png1x => Some(1_500_000),
                    BudgetTier::Jpeg085 => Some(100_000),
                }
            },
            PASTEBOARD_BUDGET_BYTES,
        )
        .unwrap();
        assert_eq!(choice.tier, BudgetTier::Jpeg085);
        assert_eq!(seen, BudgetTier::ORDER.to_vec());
    }

    #[test]
    fn no_encoding_at_all_yields_none() {
        assert_eq!(decide(|_| None, PASTEBOARD_BUDGET_BYTES), None);
        assert_eq!(
            decide_from_sizes([None, None, None], PASTEBOARD_BUDGET_BYTES),
            None
        );
    }
}
