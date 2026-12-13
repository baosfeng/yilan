//! 额度统一模型：窗口 / 百分比限额 / 余额。
//!
//! 口径（`docs/12-M5契约.md`）：
//! - 只有「已用」方向的 provider 在 provider 内做 `1 - x`；模型层永远只存「剩余」。
//! - `remaining = None` 表示**不可得**（字段缺失 / 分母 ≤ 0 / NaN），绝不补 0：
//!   `None` 与 `Some(0.0)` 是两件事，前者显示「—」且不参与告警分档。
//! - 数值钳制只发生在「服务端明确给出的有限数值」上。

use serde::{Deserialize, Serialize};

/// 额度窗口种类。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    Session,
    Daily,
    Weekly,
    Monthly,
    Custom,
}

impl WindowKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WindowKind::Session => "session",
            WindowKind::Daily => "daily",
            WindowKind::Weekly => "weekly",
            WindowKind::Monthly => "monthly",
            WindowKind::Custom => "custom",
        }
    }

    /// 时长 → 种类：<21600 会话、<129600 日、<1728000 周、<3456000 月、其余 custom。
    pub fn from_secs(duration_secs: i64) -> Self {
        if duration_secs < 21_600 {
            WindowKind::Session
        } else if duration_secs < 129_600 {
            WindowKind::Daily
        } else if duration_secs < 1_728_000 {
            WindowKind::Weekly
        } else if duration_secs < 3_456_000 {
            WindowKind::Monthly
        } else {
            WindowKind::Custom
        }
    }

    /// 固定展示名（会话 / 每日 / 每周 / 每月 / 自定义）。
    pub fn title(self) -> &'static str {
        match self {
            WindowKind::Session => "会话",
            WindowKind::Daily => "每日",
            WindowKind::Weekly => "每周",
            WindowKind::Monthly => "每月",
            WindowKind::Custom => "自定义",
        }
    }
}

/// 额度窗口：种类 + 时长 + 下次重置时刻。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuotaWindow {
    pub kind: WindowKind,
    pub duration_secs: i64,
    pub resets_at_ms: i64,
}

impl QuotaWindow {
    pub fn new(kind: WindowKind, duration_secs: i64, resets_at_ms: i64) -> Self {
        Self {
            kind,
            duration_secs,
            resets_at_ms,
        }
    }

    /// 按服务端给的时长推断种类（18000 → 会话、604800 → 每周）。
    pub fn from_secs(duration_secs: i64, resets_at_ms: i64) -> Self {
        Self::new(
            WindowKind::from_secs(duration_secs),
            duration_secs,
            resets_at_ms,
        )
    }

    /// 周期稳定标识（恢复通知的唯一周期键）：`session@<epoch_s>`。
    pub fn cycle_id(&self) -> String {
        format!(
            "{}@{}",
            self.kind.as_str(),
            self.resets_at_ms.div_euclid(1_000)
        )
    }

    /// 展示标题：会话按时长给「5 小时」，周 / 月给「每周 / 每月」，custom 按天。
    pub fn title(&self) -> String {
        match self.kind {
            WindowKind::Session => {
                let hours = self.duration_secs as f64 / 3_600.0;
                if hours >= 1.0 {
                    format!("{} 小时", hours.round() as i64)
                } else {
                    WindowKind::Session.title().to_string()
                }
            }
            WindowKind::Daily | WindowKind::Weekly | WindowKind::Monthly => {
                self.kind.title().to_string()
            }
            WindowKind::Custom => {
                let days = self.duration_secs as f64 / 86_400.0;
                if days >= 1.0 {
                    format!("{} 天", days.round() as i64)
                } else {
                    WindowKind::Custom.title().to_string()
                }
            }
        }
    }
}

/// 按百分比计量的额度窗口（或一条余额行）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PercentLimit {
    /// 稳定标识（提醒状态键的一半，改了会让阈值提醒重发）。
    pub id: String,
    pub title: String,
    /// 剩余比例 0..1；`None` = 不可得。
    pub remaining: Option<f64>,
    pub resets_at_ms: Option<i64>,
    pub used: Option<f64>,
    pub limit: Option<f64>,
    /// 绝对值单位（"USD" / "credits" / 币种代码）；`None` = 无绝对值明细。
    pub unit: Option<String>,
    /// 状态角标（「已限流」/「无限制」）。
    pub badge: Option<String>,
    /// 窗口信息；`None` = provider 未声明窗口（余额型 / 只有重置时刻）。
    pub window: Option<QuotaWindow>,
}

impl PercentLimit {
    pub fn new(id: impl Into<String>, title: impl Into<String>, remaining: Option<f64>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            remaining: clamp_fraction(remaining),
            resets_at_ms: None,
            used: None,
            limit: None,
            unit: None,
            badge: None,
            window: None,
        }
    }

    pub fn with_resets(mut self, resets_at_ms: Option<i64>) -> Self {
        self.resets_at_ms = resets_at_ms;
        self
    }

    /// 挂窗口；窗口存在时两者必须指向同一时刻（契约）。
    pub fn with_window(mut self, window: Option<QuotaWindow>) -> Self {
        if let Some(window) = window {
            self.resets_at_ms.get_or_insert(window.resets_at_ms);
            self.window = Some(window);
        }
        self
    }

    pub fn with_amounts(
        mut self,
        used: Option<f64>,
        limit: Option<f64>,
        unit: Option<&str>,
    ) -> Self {
        self.used = used;
        self.limit = limit;
        self.unit = unit.map(str::to_string);
        self
    }

    pub fn with_badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// 告警分档（契约 `BillingCellLayout`）。
    pub fn level(&self) -> Level {
        level_of(self.remaining)
    }

    /// 剩余百分比（0..100）；`None` 保持 `None`。
    pub fn remaining_percent(&self) -> Option<f64> {
        self.remaining.map(|r| r * 100.0)
    }
}

/// 计费周期（起止 UTC 毫秒）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Period {
    pub fn new(start_ms: i64, end_ms: i64) -> Self {
        Self { start_ms, end_ms }
    }

    pub fn duration_secs(&self) -> i64 {
        (self.end_ms - self.start_ms) / 1_000
    }
}

/// 套餐内含额度（如 Ollama 月度 allowance）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IncludedBalance {
    pub remaining: f64,
    pub allowance: f64,
    pub period: Option<Period>,
}

impl IncludedBalance {
    pub fn new(remaining: f64, allowance: f64, period: Option<Period>) -> Self {
        Self {
            remaining,
            allowance,
            period,
        }
    }

    /// 剩余比例；分母 ≤ 0 或非有限 → `None`（不可得，不是 0%）。
    pub fn remaining_fraction(&self) -> Option<f64> {
        if !self.allowance.is_finite() || self.allowance <= 0.0 || !self.remaining.is_finite() {
            return None;
        }
        Some((self.remaining / self.allowance).clamp(0.0, 1.0))
    }
}

/// 一个实例的余额视图。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Balance {
    pub included: Option<IncludedBalance>,
    pub purchased: Option<f64>,
    /// "USD" / "CNY"；默认 USD。
    pub currency: String,
    pub limits: Vec<PercentLimit>,
}

impl Balance {
    pub fn new(currency: impl Into<String>) -> Self {
        Self {
            included: None,
            purchased: None,
            currency: currency.into(),
            limits: Vec::new(),
        }
    }

    pub fn usd() -> Self {
        Self::new("USD")
    }

    pub fn with_included(mut self, included: Option<IncludedBalance>) -> Self {
        self.included = included;
        self
    }

    pub fn with_purchased(mut self, purchased: Option<f64>) -> Self {
        self.purchased = purchased;
        self
    }

    pub fn with_limits(mut self, limits: Vec<PercentLimit>) -> Self {
        self.limits = limits;
        self
    }

    pub fn limit(&self, id: &str) -> Option<&PercentLimit> {
        self.limits.iter().find(|limit| limit.id == id)
    }

    /// 完全没有任何可展示数据（UI 走「无数据」而不是「0」）。
    pub fn is_empty(&self) -> bool {
        self.included.is_none() && self.purchased.is_none() && self.limits.is_empty()
    }
}

/// 告警分档。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Normal,
    Warn,
    Danger,
    Unavailable,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Normal => "normal",
            Level::Warn => "warn",
            Level::Danger => "danger",
            Level::Unavailable => "unavailable",
        }
    }
}

/// 分档：不可得 → unavailable；<20% danger；<50% warn；其余 normal。
pub fn level_of(remaining: Option<f64>) -> Level {
    match clamp_fraction(remaining) {
        None => Level::Unavailable,
        Some(value) if value < 0.2 => Level::Danger,
        Some(value) if value < 0.5 => Level::Warn,
        Some(_) => Level::Normal,
    }
}

/// 有限数值 → 钳到 0..1；`None` / NaN / ±inf 保持 `None`（不可得）。
pub fn clamp_fraction(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0))
}

/// 已用百分比（0..100）→ 剩余比例；缺失 / 非有限 → `None`。
pub fn remaining_from_used_percent(used_percent: Option<f64>) -> Option<f64> {
    let used = used_percent.filter(|v| v.is_finite())?;
    Some((1.0 - used / 100.0).clamp(0.0, 1.0))
}

/// 已用 / 上限 → 剩余比例；任一端缺失、分母 ≤ 0、非有限 → `None`。
pub fn remaining_from_amounts(used: Option<f64>, limit: Option<f64>) -> Option<f64> {
    let used = used.filter(|v| v.is_finite())?;
    let limit = limit.filter(|v| v.is_finite())?;
    if limit <= 0.0 {
        return None;
    }
    Some((1.0 - used / limit).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_kind_tiers_follow_contract() {
        assert_eq!(WindowKind::from_secs(18_000), WindowKind::Session);
        assert_eq!(WindowKind::from_secs(21_599), WindowKind::Session);
        assert_eq!(WindowKind::from_secs(21_600), WindowKind::Daily);
        assert_eq!(WindowKind::from_secs(86_400), WindowKind::Daily);
        assert_eq!(WindowKind::from_secs(604_800), WindowKind::Weekly);
        assert_eq!(WindowKind::from_secs(2_592_000), WindowKind::Monthly);
        assert_eq!(WindowKind::from_secs(3_456_000), WindowKind::Custom);
    }

    #[test]
    fn cycle_id_is_kind_and_epoch_seconds() {
        let window = QuotaWindow::new(WindowKind::Session, 18_000, 1_763_222_400_000);
        assert_eq!(window.cycle_id(), "session@1763222400");
        let weekly = QuotaWindow::new(WindowKind::Weekly, 604_800, 1_763_222_400_999);
        assert_eq!(weekly.cycle_id(), "weekly@1763222400");
    }

    #[test]
    fn window_titles() {
        assert_eq!(
            QuotaWindow::new(WindowKind::Session, 18_000, 0).title(),
            "5 小时"
        );
        assert_eq!(
            QuotaWindow::new(WindowKind::Weekly, 604_800, 0).title(),
            "每周"
        );
        assert_eq!(
            QuotaWindow::new(WindowKind::Custom, 3 * 86_400, 0).title(),
            "3 天"
        );
        assert_eq!(
            QuotaWindow::new(WindowKind::Session, 600, 0).title(),
            "会话"
        );
    }

    #[test]
    fn unavailable_and_zero_are_distinct() {
        assert_eq!(clamp_fraction(None), None);
        assert_eq!(clamp_fraction(Some(f64::NAN)), None);
        assert_eq!(clamp_fraction(Some(f64::INFINITY)), None);
        assert_eq!(clamp_fraction(Some(0.0)), Some(0.0));
        assert_eq!(clamp_fraction(Some(-1.0)), Some(0.0));
        assert_eq!(clamp_fraction(Some(1.5)), Some(1.0));
    }

    #[test]
    fn level_mapping() {
        assert_eq!(level_of(None), Level::Unavailable);
        assert_eq!(level_of(Some(0.0)), Level::Danger);
        assert_eq!(level_of(Some(0.19)), Level::Danger);
        assert_eq!(level_of(Some(0.2)), Level::Warn);
        assert_eq!(level_of(Some(0.49)), Level::Warn);
        assert_eq!(level_of(Some(0.5)), Level::Normal);
        assert_eq!(level_of(Some(1.0)), Level::Normal);
    }

    #[test]
    fn used_percent_to_remaining() {
        assert_eq!(remaining_from_used_percent(Some(0.0)), Some(1.0));
        assert_eq!(remaining_from_used_percent(Some(100.0)), Some(0.0));
        assert_eq!(remaining_from_used_percent(Some(150.0)), Some(0.0));
        assert!((remaining_from_used_percent(Some(42.0)).unwrap() - 0.58).abs() < 1e-9);
        assert_eq!(remaining_from_used_percent(None), None);
        assert_eq!(remaining_from_used_percent(Some(f64::NAN)), None);
    }

    #[test]
    fn amounts_to_remaining_rejects_zero_denominator() {
        assert_eq!(remaining_from_amounts(Some(50.0), Some(100.0)), Some(0.5));
        assert_eq!(remaining_from_amounts(Some(0.0), Some(0.0)), None);
        assert_eq!(remaining_from_amounts(Some(0.0), None), None);
        assert_eq!(remaining_from_amounts(None, Some(100.0)), None);
        assert_eq!(remaining_from_amounts(Some(200.0), Some(100.0)), Some(0.0));
    }

    #[test]
    fn included_fraction_rejects_bad_allowance() {
        let ok = IncludedBalance::new(8.0, 10.0, None);
        assert_eq!(ok.remaining_fraction(), Some(0.8));
        assert_eq!(
            IncludedBalance::new(1.0, 0.0, None).remaining_fraction(),
            None
        );
        assert_eq!(
            IncludedBalance::new(f64::NAN, 10.0, None).remaining_fraction(),
            None
        );
        assert_eq!(
            IncludedBalance::new(20.0, 10.0, None).remaining_fraction(),
            Some(1.0)
        );
    }

    #[test]
    fn percent_limit_builders_keep_single_reset_instant() {
        let window = QuotaWindow::new(WindowKind::Weekly, 604_800, 1_763_222_400_000);
        let limit =
            PercentLimit::new("claude-weekly", "每周", Some(0.4)).with_window(Some(window.clone()));
        assert_eq!(limit.resets_at_ms, Some(1_763_222_400_000));
        assert_eq!(limit.window, Some(window));
        assert_eq!(limit.remaining_percent(), Some(40.0));
        assert_eq!(limit.level(), Level::Warn);
    }

    #[test]
    fn balance_lookup_and_emptiness() {
        let balance =
            Balance::usd().with_limits(vec![PercentLimit::new("session", "5 小时", Some(0.9))]);
        assert!(balance.limit("session").is_some());
        assert!(balance.limit("weekly").is_none());
        assert!(!balance.is_empty());
        assert!(Balance::usd().is_empty());
    }
}
