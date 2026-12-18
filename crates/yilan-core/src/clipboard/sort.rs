//! 剪贴板列表排序模式（M16.2 · G3）与置顶项位置（M16.4 · G13）。
//!
//! 只产出白名单枚举与字面量；SQL 的 ORDER BY 在 store 层按枚举选静态串，绝不拼接用户输入。

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ClipSortMode {
    /// 最近一次复制时间倒序（默认）；手动 sort_order 只在该模式生效。
    #[default]
    LastCopiedAt,
    /// 首次复制时间升序（最早在前）。
    FirstCopiedAt,
    /// 复制次数降序。
    NumberOfCopies,
}

impl ClipSortMode {
    /// 未知值、空值回落默认（lastCopiedAt）；同时接受 camelCase 与 snake_case。
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("").trim() {
            "firstCopiedAt" | "first_copied_at" => Self::FirstCopiedAt,
            "numberOfCopies" | "number_of_copies" => Self::NumberOfCopies,
            _ => Self::LastCopiedAt,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LastCopiedAt => "lastCopiedAt",
            Self::FirstCopiedAt => "firstCopiedAt",
            Self::NumberOfCopies => "numberOfCopies",
        }
    }
}

/// 置顶项（本仓即「收藏」`is_pinned`）排最前还是排最后（M16.4 · G13）。
/// 默认 `top` 保持旧行为；只影响列表排序，不参与搜索评分。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ClipPinTo {
    #[default]
    Top,
    Bottom,
}

impl ClipPinTo {
    /// 未知值、空值回落默认（top）。
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "bottom" => Self::Bottom,
            _ => Self::Top,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ClipPinTo, ClipSortMode};

    #[test]
    fn parse_accepts_both_spellings_and_falls_back() {
        assert_eq!(ClipSortMode::parse(None), ClipSortMode::LastCopiedAt);
        assert_eq!(
            ClipSortMode::parse(Some("nope")),
            ClipSortMode::LastCopiedAt
        );
        assert_eq!(
            ClipSortMode::parse(Some("firstCopiedAt")),
            ClipSortMode::FirstCopiedAt
        );
        assert_eq!(
            ClipSortMode::parse(Some("number_of_copies")),
            ClipSortMode::NumberOfCopies
        );
        assert_eq!(ClipSortMode::NumberOfCopies.as_str(), "numberOfCopies");
    }

    #[test]
    fn pin_to_parses_bottom_and_falls_back_to_top() {
        assert_eq!(ClipPinTo::parse(None), ClipPinTo::Top);
        assert_eq!(ClipPinTo::parse(Some("top")), ClipPinTo::Top);
        assert_eq!(ClipPinTo::parse(Some("nope")), ClipPinTo::Top);
        assert_eq!(ClipPinTo::parse(Some("bottom")), ClipPinTo::Bottom);
        assert_eq!(ClipPinTo::parse(Some(" BOTTOM ")), ClipPinTo::Bottom);
        assert_eq!(ClipPinTo::Top.as_str(), "top");
        assert_eq!(ClipPinTo::Bottom.as_str(), "bottom");
    }
}
