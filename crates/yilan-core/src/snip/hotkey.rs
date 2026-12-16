//! 截图全局热键的纯映射：键位字符串 → 动作，非法 / 重复 / 缺省回落在 core 判定。
//!
//! 契约：`docs/14-M6契约.md` §1.11（全局热键与窗内键位是两套，不可混用）、
//! `docs/20-对标差距与新里程碑.md` 10.4（六个热键真正注册、改设置即时重注册）。
//! 平台侧只把 [`Chord`] 翻成系统键码并注册；本模块不出现 tauri / objc2。

use crate::settings2::features::SnipHotkeys;

/// 六个全局热键对应的启动模式（顺序与设置页 / `SnipHotkeys` 字段一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SnipAction {
    Region,
    Window,
    FullScreen,
    Scroll,
    Ocr,
    Pin,
}

impl SnipAction {
    pub const ALL: [Self; 6] = [
        Self::Region,
        Self::Window,
        Self::FullScreen,
        Self::Scroll,
        Self::Ocr,
        Self::Pin,
    ];

    /// 稳定 slug：设置命令、事件载荷与前端状态表都用它。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Window => "window",
            Self::FullScreen => "fullScreen",
            Self::Scroll => "scroll",
            Self::Ocr => "ocr",
            Self::Pin => "pin",
        }
    }

    /// 设置页行标题。
    pub fn label(self) -> &'static str {
        match self {
            Self::Region => "区域截图",
            Self::Window => "窗口截图",
            Self::FullScreen => "全屏截图",
            Self::Scroll => "滚动截图",
            Self::Ocr => "识别文字",
            Self::Pin => "截图并贴图",
        }
    }

    /// 触发的行为是否已落地：scroll（M11.3）/ ocr（M11.1）只注册并给提示。
    pub fn implemented(self) -> bool {
        !matches!(self, Self::Scroll | Self::Ocr)
    }

    /// 未落地动作给用户看的文案（已落地返回 None）。
    pub fn pending_note(self) -> Option<&'static str> {
        match self {
            Self::Scroll => Some("滚动截图随 M11.3 落地，本次不截图"),
            Self::Ocr => Some("识别文字随 M11.1 落地，本次不识别"),
            _ => None,
        }
    }

    /// 该动作在设置里的配置串。
    pub fn configured(self, hotkeys: &SnipHotkeys) -> &str {
        match self {
            Self::Region => &hotkeys.region,
            Self::Window => &hotkeys.window,
            Self::FullScreen => &hotkeys.full_screen,
            Self::Scroll => &hotkeys.scroll,
            Self::Ocr => &hotkeys.ocr,
            Self::Pin => &hotkeys.pin,
        }
    }

    /// 内置默认串（与 `SnipHotkeys::default()` 同一口径）。
    pub fn default_chord(self) -> &'static str {
        match self {
            Self::Region => "ctrl+shift+s",
            Self::Window => "ctrl+shift+w",
            Self::FullScreen => "ctrl+shift+f",
            Self::Scroll => "ctrl+shift+l",
            Self::Ocr => "ctrl+shift+o",
            Self::Pin => "ctrl+shift+p",
        }
    }
}

/// 修饰键；展示顺序固定 `⌃⌥⇧⌘`（与设置页 `formatHotkey` 同口径）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Meta,
}

impl Modifier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ctrl => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Meta => "meta",
        }
    }

    /// macOS 键位符号。
    pub fn glyph(self) -> char {
        match self {
            Self::Ctrl => '⌃',
            Self::Alt => '⌥',
            Self::Shift => '⇧',
            Self::Meta => '⌘',
        }
    }

    fn order(self) -> u8 {
        match self {
            Self::Ctrl => 0,
            Self::Alt => 1,
            Self::Shift => 2,
            Self::Meta => 3,
        }
    }

    fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Some(Self::Ctrl),
            "alt" | "option" | "opt" => Some(Self::Alt),
            "shift" => Some(Self::Shift),
            "meta" | "cmd" | "command" | "super" | "win" | "windows" => Some(Self::Meta),
            _ => None,
        }
    }
}

/// 归一后的键位：修饰键有序去重 + 小写键名（`s` / `9` / `f5`）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub modifiers: Vec<Modifier>,
    pub key: String,
}

impl Chord {
    /// 解析 accelerator 串；非法返回 None（调用方按「未注册」处理，不静默换默认）。
    pub fn parse(raw: &str) -> Option<Self> {
        let tokens: Vec<&str> = raw
            .split('+')
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .collect();
        let (key_token, modifier_tokens) = tokens.split_last()?;
        let key = normalize_key(key_token)?;
        let mut modifiers = Vec::with_capacity(modifier_tokens.len());
        for token in modifier_tokens {
            let modifier = Modifier::parse(token)?;
            if !modifiers.contains(&modifier) {
                modifiers.push(modifier);
            }
        }
        modifiers.sort_by_key(|modifier| modifier.order());
        // 裸字母 / 数字会吞掉全局输入，必须带修饰键；F1–F20 允许单独用（设置页录制控件同口径）。
        if modifiers.is_empty() && !is_function_key(&key) {
            return None;
        }
        Some(Self { modifiers, key })
    }

    /// 写回设置用的 accelerator 串（`ctrl+shift+s`）。
    pub fn accelerator(&self) -> String {
        let mut parts: Vec<String> = self
            .modifiers
            .iter()
            .map(|modifier| modifier.as_str().to_string())
            .collect();
        parts.push(self.key.clone());
        parts.join("+")
    }

    /// 展示串（`⌃⇧S` / `⌃F5`）。
    pub fn label(&self) -> String {
        let mut text: String = self
            .modifiers
            .iter()
            .map(|modifier| modifier.glyph())
            .collect();
        text.push_str(&self.key.to_ascii_uppercase());
        text
    }
}

/// F1–F20：可单独作为全局热键。
fn is_function_key(key: &str) -> bool {
    key.strip_prefix('f')
        .and_then(|rest| rest.parse::<u8>().ok())
        .is_some_and(|number| (1..=20).contains(&number))
}

fn normalize_key(token: &str) -> Option<String> {
    let lower = token.trim().to_ascii_lowercase();
    let mut chars = lower.chars();
    match (chars.next(), chars.next()) {
        (Some(single), None) if single.is_ascii_alphanumeric() => Some(lower),
        _ if is_function_key(&lower) => Some(lower),
        _ => None,
    }
}

/// 一条热键不能注册的原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Issue {
    /// 串本身非法（缺修饰键、未知修饰键、键名不认）。
    Invalid { raw: String },
    /// 与先出现的动作撞了同一个键；后出现者不注册。
    Duplicate { first: SnipAction },
}

impl Issue {
    /// 状态码：与平台侧注册结果共用一套 `state` 取值。
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid { .. } => "invalid",
            Self::Duplicate { .. } => "duplicate",
        }
    }

    /// 设置页一行说明。
    pub fn message(&self) -> String {
        match self {
            Self::Invalid { raw } => {
                format!("键位无效（{raw}），未注册；需带 ⌃/⌥/⇧/⌘ 修饰键或 F1–F20")
            }
            Self::Duplicate { first } => {
                format!("快捷键被占用：与「{}」重复，未注册", first.label())
            }
        }
    }
}

/// 一个动作的解析结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub action: SnipAction,
    /// 归一后的源串：配置为空时是回落后的默认串。
    pub raw: String,
    pub chord: Option<Chord>,
    /// true = 配置为空，用了默认键。
    pub fallback: bool,
    pub issue: Option<Issue>,
}

impl Entry {
    /// 展示串：合法用键位符号，非法回显原始串。
    pub fn display(&self) -> String {
        self.chord
            .as_ref()
            .map(Chord::label)
            .unwrap_or_else(|| self.raw.clone())
    }

    /// 是否应该注册（解析成功且不冲突）。
    pub fn registerable(&self) -> bool {
        self.issue.is_none() && self.chord.is_some()
    }
}

/// 六个动作的完整计划：注册哪些、哪些被跳过、各自为什么。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub entries: Vec<Entry>,
}

impl Plan {
    /// 解析设置：空串回落默认；非法保留原串并标记；重复键按动作顺序先到先得。
    pub fn resolve(hotkeys: &SnipHotkeys) -> Self {
        let mut entries: Vec<Entry> = SnipAction::ALL
            .into_iter()
            .map(|action| {
                let configured = action.configured(hotkeys).trim().to_string();
                let (raw, fallback) = if configured.is_empty() {
                    (action.default_chord().to_string(), true)
                } else {
                    (configured, false)
                };
                let chord = Chord::parse(&raw);
                let issue = chord.is_none().then(|| Issue::Invalid { raw: raw.clone() });
                Entry {
                    action,
                    raw,
                    chord,
                    fallback,
                    issue,
                }
            })
            .collect();
        let mut seen: Vec<(Chord, SnipAction)> = Vec::new();
        for entry in &mut entries {
            let Some(chord) = entry.chord.clone() else {
                continue;
            };
            match seen.iter().find(|(existing, _)| *existing == chord) {
                Some((_, first)) => entry.issue = Some(Issue::Duplicate { first: *first }),
                None => seen.push((chord, entry.action)),
            }
        }
        Self { entries }
    }

    pub fn entry(&self, action: SnipAction) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.action == action)
    }

    /// 真正要注册的条目（按动作顺序）。
    pub fn registerable(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| entry.registerable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action_of(plan: &Plan, action: SnipAction) -> &Entry {
        plan.entry(action).expect("六个动作都在计划里")
    }

    #[test]
    fn defaults_are_all_registerable() {
        let plan = Plan::resolve(&SnipHotkeys::default());
        assert_eq!(plan.registerable().count(), 6, "默认六个热键全部可注册");
        for entry in &plan.entries {
            assert!(!entry.fallback, "默认配置不标记回落");
            assert!(entry.issue.is_none());
        }
        assert_eq!(action_of(&plan, SnipAction::Region).display(), "⌃⇧S");
        assert_eq!(action_of(&plan, SnipAction::Pin).display(), "⌃⇧P");
    }

    #[test]
    fn blank_falls_back_to_default() {
        let hotkeys = SnipHotkeys {
            region: "   ".into(),
            window: String::new(),
            ..SnipHotkeys::default()
        };
        let plan = Plan::resolve(&hotkeys);
        let region = action_of(&plan, SnipAction::Region);
        assert!(region.fallback, "空串标记回落");
        assert_eq!(region.chord, Chord::parse("ctrl+shift+s"));
        assert_eq!(region.raw, "ctrl+shift+s");
        assert_eq!(plan.registerable().count(), 6, "回落项照常注册");
    }

    #[test]
    fn invalid_chords_are_rejected() {
        for raw in [
            "",
            "ctrl+",
            "+",
            "shift+ctrl",
            "s",
            "9",
            "ctrl+shift+ss",
            "ctrl+hyper+s",
            "ctrl+shift+f21",
            "ctrl+shift+空格",
        ] {
            assert_eq!(Chord::parse(raw), None, "{raw:?} 应判非法");
        }
    }

    #[test]
    fn modifier_aliases_and_case_are_normalized() {
        let plain = Chord::parse("ctrl+shift+s").expect("合法");
        for raw in ["Control+Shift+S", "ctrl + shift + s", "shift+ctrl+s"] {
            assert_eq!(Chord::parse(raw), Some(plain.clone()), "{raw} 应归一");
        }
        assert_eq!(plain.accelerator(), "ctrl+shift+s");
        assert_eq!(plain.label(), "⌃⇧S");
        let meta = Chord::parse("Cmd+Option+P").expect("合法");
        assert_eq!(meta.accelerator(), "alt+meta+p");
        assert_eq!(meta.label(), "⌥⌘P");
    }

    #[test]
    fn function_keys_may_be_bare() {
        assert!(Chord::parse("f5").is_some(), "F5 可单独用");
        assert_eq!(Chord::parse("f5").unwrap().label(), "F5");
        assert!(Chord::parse("ctrl+f20").is_some());
        assert!(Chord::parse("f21").is_none(), "F21 不在支持范围");
    }

    #[test]
    fn duplicate_is_marked_on_the_later_action() {
        let hotkeys = SnipHotkeys {
            window: "ctrl+shift+s".into(),
            ..SnipHotkeys::default()
        };
        let plan = Plan::resolve(&hotkeys);
        let window = action_of(&plan, SnipAction::Window);
        assert_eq!(
            window.issue,
            Some(Issue::Duplicate {
                first: SnipAction::Region
            })
        );
        assert!(!window.registerable());
        assert!(
            window
                .issue
                .as_ref()
                .unwrap()
                .message()
                .contains("区域截图"),
            "提示要指出撞了谁"
        );
        assert_eq!(plan.registerable().count(), 5, "先到先得，只少注册一个");
    }

    #[test]
    fn duplicate_is_detected_against_a_fallback_chord() {
        // pin 留空 → 回落默认 ctrl+shift+p；ocr 显式配成同一个键。
        // 动作顺序上 ocr 在 pin 之前，故先到先得：ocr 注册，回落的 pin 被判重复。
        let hotkeys = SnipHotkeys {
            pin: String::new(),
            ocr: "ctrl+shift+p".into(),
            ..SnipHotkeys::default()
        };
        let plan = Plan::resolve(&hotkeys);
        assert!(action_of(&plan, SnipAction::Ocr).registerable());
        let pin = action_of(&plan, SnipAction::Pin);
        assert!(pin.fallback, "pin 是回落项");
        assert_eq!(
            pin.issue,
            Some(Issue::Duplicate {
                first: SnipAction::Ocr
            }),
            "显式配置与回落默认撞键也要检出"
        );
    }

    #[test]
    fn invalid_entry_keeps_raw_for_display() {
        let hotkeys = SnipHotkeys {
            scroll: "ctrl+shift+".into(),
            ..SnipHotkeys::default()
        };
        let plan = Plan::resolve(&hotkeys);
        let scroll = action_of(&plan, SnipAction::Scroll);
        assert_eq!(scroll.display(), "ctrl+shift+");
        assert_eq!(scroll.issue.as_ref().map(Issue::code), Some("invalid"));
    }

    #[test]
    fn pending_actions_are_explicitly_marked() {
        assert!(SnipAction::Region.implemented());
        assert!(SnipAction::Window.implemented());
        assert!(SnipAction::FullScreen.implemented());
        assert!(SnipAction::Pin.implemented());
        assert!(!SnipAction::Scroll.implemented());
        assert!(!SnipAction::Ocr.implemented());
        assert!(SnipAction::Scroll.pending_note().unwrap().contains("M11.3"));
        assert!(SnipAction::Ocr.pending_note().unwrap().contains("M11.1"));
    }
}
