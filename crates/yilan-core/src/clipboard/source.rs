//! 来源 App 过滤口径（M12.3）：纯逻辑，DB 条件与 UI 文案共用一套。
//!
//! 三种取值：不过滤 / 只看「空来源」/ 看某个 bundle id。
//! 空来源用哨兵 `__none__` 表示：空字符串在命令参数里与「没传」无法区分。

/// 「空来源」的哨兵值（前端选中「—」时传它）。
pub const UNKNOWN_SOURCE: &str = "__none__";

/// 列表 / 搜索的来源过滤条件。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SourceFilter {
    /// 不过滤（默认）。
    #[default]
    Any,
    /// 只看拿不到来源的条目。
    Unknown,
    /// 只看某个来源 App。
    App(String),
}

impl SourceFilter {
    /// 命令参数 → 过滤条件；空白归一为 Any。
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            None | Some("") => Self::Any,
            Some(UNKNOWN_SOURCE) => Self::Unknown,
            Some(bundle) => Self::App(bundle.to_string()),
        }
    }

    /// SQL 参数：Any → None；Unknown → Some(""）；App → Some(bundle)。
    ///
    /// 空串在 SQL 里专指「source_bundle_id 为空或 NULL」，「不过滤」用 NULL 表示。
    pub fn sql_param(&self) -> Option<&str> {
        match self {
            Self::Any => None,
            Self::Unknown => Some(""),
            Self::App(bundle) => Some(bundle.as_str()),
        }
    }

    /// 是否在过滤（UI 用：决定要不要显示「已筛选」态）。
    pub fn is_active(&self) -> bool {
        !matches!(self, Self::Any)
    }

    /// 列表里展示的文案：空来源就是「—」，不隐藏。
    pub fn label(&self) -> String {
        match self {
            Self::Any => "全部来源".to_string(),
            Self::Unknown => "—".to_string(),
            Self::App(bundle) => bundle.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_normalizes_blank_to_any() {
        assert_eq!(SourceFilter::parse(None), SourceFilter::Any);
        assert_eq!(SourceFilter::parse(Some("")), SourceFilter::Any);
        assert_eq!(SourceFilter::parse(Some("   ")), SourceFilter::Any);
        assert_eq!(
            SourceFilter::parse(Some(UNKNOWN_SOURCE)),
            SourceFilter::Unknown
        );
        assert_eq!(
            SourceFilter::parse(Some(" com.apple.Safari ")),
            SourceFilter::App("com.apple.Safari".to_string())
        );
    }

    #[test]
    fn sql_param_separates_no_filter_from_empty_source() {
        assert_eq!(SourceFilter::Any.sql_param(), None);
        assert_eq!(SourceFilter::Unknown.sql_param(), Some(""));
        assert_eq!(
            SourceFilter::App("com.apple.Safari".to_string()).sql_param(),
            Some("com.apple.Safari")
        );
    }

    #[test]
    fn labels_keep_unknown_visible() {
        assert_eq!(SourceFilter::Any.label(), "全部来源");
        assert_eq!(SourceFilter::Unknown.label(), "—");
        assert!(SourceFilter::Unknown.is_active());
        assert!(SourceFilter::App("a".into()).is_active());
    }
}
