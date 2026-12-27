//! 系统保留键预检与全量冲突矩阵（M24 · D4）。
//!
//! 纯函数：把 7 个可配置全局热键（剪贴板呼出 + 截图 6 键）统一成 [`NamedHotkey`]，
//! 检查系统保留键（reserved）、组内重复（duplicate）与跨组重复（cross）。
//! 前端 `ui/src/lib/settings/hotkey.ts` 持有同口径镜像表（单测对账，改表要两边同步）。

use serde::Serialize;

use super::hotkey::{Modifier, SnipAction};
use crate::settings2::features::{Hotkey as ClipboardHotkey, SnipHotkeys};

/// 热键分组：截图六键 / 剪贴板呼出。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeyGroup {
    Snip,
    Clipboard,
}

impl HotkeyGroup {
    /// 组名（中文，用于冲突原因文案）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Snip => "截图",
            Self::Clipboard => "剪贴板",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Snip => "snip",
            Self::Clipboard => "clipboard",
        }
    }
}

/// 冲突类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    /// 同组内键位重复。
    Duplicate,
    /// 跨组键位重复。
    Cross,
    /// 命中 macOS 系统保留键 / 应用菜单键。
    Reserved,
}

impl ConflictKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Duplicate => "duplicate",
            Self::Cross => "cross",
            Self::Reserved => "reserved",
        }
    }
}

/// 一条参与冲突矩阵的热键。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedHotkey {
    /// 稳定 id：`clipboard` 或截图动作 slug（region / window / fullScreen / scroll / ocr / pin）。
    pub id: String,
    pub label: String,
    pub group: HotkeyGroup,
    /// accelerator 串（`ctrl+shift+s` / `meta+space`）；空串或非法串不参与冲突比较。
    pub chord: String,
}

impl NamedHotkey {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        group: HotkeyGroup,
        chord: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group,
            chord: chord.into(),
        }
    }
}

/// 冲突对方（矩阵条目里 `others` 的元素）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyPeer {
    pub id: String,
    pub label: String,
    pub group: HotkeyGroup,
    pub display: String,
}

/// 一条冲突：涉及哪个热键、键位、原因与对方。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConflict {
    pub kind: ConflictKind,
    pub id: String,
    pub label: String,
    pub group: HotkeyGroup,
    /// 归一后的 accelerator 串。
    pub chord: String,
    /// 展示串（⌃⇧S / ⌘⇧3）。
    pub display: String,
    /// 中文原因文案（可直接用于设置页提示与后端 detail）。
    pub reason: String,
    /// 冲突对方；保留键冲突为空。
    pub others: Vec<HotkeyPeer>,
}

/// macOS 系统保留 / 系统级常用键表：`(归一 accelerator, 中文原因)`。
///
/// 覆盖契约 D4 指定的全部键位：⌘Space、⌥⌘Space、⌘⇧3/4/5、⌃⌘Q、⌘Tab、
/// ⌘H / ⌘M / ⌘Q / ⌘W / ⌘,，以及编辑 / 文件菜单键 ⌘C/V/X/Z/A/S/F/O/P/T/N/R。
pub const RESERVED_KEYS: &[(&str, &str)] = &[
    ("meta+space", "macOS 系统保留：Spotlight 搜索（⌘Space）"),
    ("alt+meta+space", "macOS 系统保留：Finder 搜索（⌥⌘Space）"),
    ("shift+meta+3", "macOS 系统保留：截取整个屏幕（⌘⇧3）"),
    ("shift+meta+4", "macOS 系统保留：截取所选区域（⌘⇧4）"),
    ("shift+meta+5", "macOS 系统保留：打开「截屏」工具（⌘⇧5）"),
    ("ctrl+meta+q", "macOS 系统保留：锁定屏幕（⌃⌘Q）"),
    ("meta+tab", "macOS 系统保留：切换应用（⌘Tab）"),
    ("meta+h", "macOS 应用菜单键：隐藏一览（⌘H）"),
    ("meta+m", "macOS 应用菜单键：最小化窗口（⌘M）"),
    ("meta+q", "macOS 应用菜单键：退出一览（⌘Q）"),
    ("meta+w", "macOS 应用菜单键：关闭窗口（⌘W）"),
    ("meta+,", "macOS 应用菜单键：打开设置（⌘,）"),
    ("meta+z", "macOS 编辑菜单键：撤销（⌘Z）"),
    ("meta+x", "macOS 编辑菜单键：剪切（⌘X）"),
    ("meta+c", "macOS 编辑菜单键：拷贝（⌘C）"),
    ("meta+v", "macOS 编辑菜单键：粘贴（⌘V）"),
    ("meta+a", "macOS 编辑菜单键：全选（⌘A）"),
    ("meta+s", "macOS 文件菜单键：保存（⌘S）"),
    ("meta+f", "macOS 菜单键：查找（⌘F）"),
    ("meta+o", "macOS 文件菜单键：打开（⌘O）"),
    ("meta+p", "macOS 文件菜单键：打印（⌘P）"),
    ("meta+t", "macOS 文件菜单键：新建标签页（⌘T）"),
    ("meta+n", "macOS 文件菜单键：新建窗口（⌘N）"),
    ("meta+r", "macOS 菜单键：刷新（⌘R）"),
];

/// 归一后的键位（比注册用 [`super::hotkey::Chord`] 宽松：保留键里的 space / tab / 逗号也要能识别）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Spec {
    modifiers: Vec<Modifier>,
    key: String,
}

impl Spec {
    fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let tokens: Vec<&str> = trimmed
            .split('+')
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .collect();
        let (key_token, modifier_tokens) = tokens.split_last()?;
        let key = normalize_key(key_token)?;
        let mut modifiers: Vec<Modifier> = Vec::with_capacity(modifier_tokens.len());
        for token in modifier_tokens {
            let modifier = parse_modifier(token)?;
            if !modifiers.contains(&modifier) {
                modifiers.push(modifier);
            }
        }
        modifiers.sort();
        Some(Self { modifiers, key })
    }

    fn accelerator(&self) -> String {
        let mut parts: Vec<String> = self
            .modifiers
            .iter()
            .map(|modifier| modifier.as_str().to_string())
            .collect();
        parts.push(self.key.clone());
        parts.join("+")
    }

    fn display(&self) -> String {
        let mut text: String = self
            .modifiers
            .iter()
            .map(|modifier| modifier.glyph())
            .collect();
        text.push_str(&self.key.to_ascii_uppercase());
        text
    }
}

fn parse_modifier(token: &str) -> Option<Modifier> {
    match token.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "ctl" => Some(Modifier::Ctrl),
        "alt" | "option" | "opt" => Some(Modifier::Alt),
        "shift" => Some(Modifier::Shift),
        "meta" | "cmd" | "command" | "super" | "win" | "windows" => Some(Modifier::Meta),
        _ => None,
    }
}

fn normalize_key(token: &str) -> Option<String> {
    if token.trim().is_empty() {
        // 空格键的原始事件值是 " "。
        return (token == " ").then(|| "space".to_string());
    }
    let lower = token.trim().to_ascii_lowercase();
    Some(match lower.as_str() {
        "space" | "spacebar" => "space".to_string(),
        "tab" => "tab".to_string(),
        "comma" => ",".to_string(),
        "enter" | "return" => "enter".to_string(),
        "esc" | "escape" => "escape".to_string(),
        _ => {
            let mut chars = lower.chars();
            match (chars.next(), chars.next()) {
                (Some(single), None) => single.to_string(),
                _ => return None,
            }
        }
    })
}

/// 候选键位命中系统保留键时返回中文原因；不是保留键（或串无法解析）返回 None。
///
/// 接受 accelerator 串与常见别名（`cmd+space`、`⌘` 等符号除外——符号由前端格式化后再传）。
pub fn reserved_reason(spec: &str) -> Option<&'static str> {
    let parsed = Spec::parse(spec)?;
    reserved_reason_for(&parsed)
}

fn reserved_reason_for(spec: &Spec) -> Option<&'static str> {
    let chord = spec.accelerator();
    RESERVED_KEYS
        .iter()
        .find(|(reserved, _)| *reserved == chord)
        .map(|(_, reason)| *reason)
}

/// 由当前设置构造 7 个可配置热键：剪贴板呼出 + 截图 6 键（空截图键按 `Plan::resolve` 同口径回落默认）。
pub fn configured_hotkeys(snip: &SnipHotkeys, clipboard: &ClipboardHotkey) -> Vec<NamedHotkey> {
    let mut list = Vec::with_capacity(7);
    list.push(NamedHotkey::new(
        "clipboard",
        "剪贴板呼出",
        HotkeyGroup::Clipboard,
        clipboard_chord(clipboard),
    ));
    for action in SnipAction::ALL {
        let configured = action.configured(snip).trim();
        let chord = if configured.is_empty() {
            action.default_chord().to_string()
        } else {
            configured.to_string()
        };
        list.push(NamedHotkey::new(
            action.as_str(),
            action.label(),
            HotkeyGroup::Snip,
            chord,
        ));
    }
    list
}

fn clipboard_chord(hotkey: &ClipboardHotkey) -> String {
    let key = hotkey.key.trim();
    if key.is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = hotkey
        .modifiers
        .iter()
        .map(|modifier| modifier.trim().to_string())
        .filter(|modifier| !modifier.is_empty())
        .collect();
    parts.push(key.to_string());
    parts.join("+")
}

/// 全量冲突矩阵：对传入的热键逐条检查保留键、组内重复与跨组重复。
///
/// 每条冲突只归属一个热键；重复 / 跨组重复双方都会各出一条（reason 里点名对方）。
/// 解析不了的 key 串（空 / 缺修饰键 / 未知键名）跳过，由后端 invalid / unsupported 状态兜底。
pub fn conflict_matrix(hotkeys: &[NamedHotkey]) -> Vec<HotkeyConflict> {
    let specs: Vec<Option<Spec>> = hotkeys
        .iter()
        .map(|hotkey| Spec::parse(&hotkey.chord))
        .collect();
    let mut conflicts = Vec::new();
    for (index, hotkey) in hotkeys.iter().enumerate() {
        let Some(spec) = specs[index].as_ref() else {
            continue;
        };
        let chord = spec.accelerator();
        let display = spec.display();
        if let Some(reason) = reserved_reason_for(spec) {
            conflicts.push(conflict(
                ConflictKind::Reserved,
                hotkey,
                &chord,
                &display,
                reason.to_string(),
                Vec::new(),
            ));
        }
        let mut same: Vec<(usize, &NamedHotkey)> = Vec::new();
        let mut cross: Vec<(usize, &NamedHotkey)> = Vec::new();
        for (other_index, other) in hotkeys.iter().enumerate() {
            if other_index == index {
                continue;
            }
            let Some(other_spec) = specs[other_index].as_ref() else {
                continue;
            };
            if other_spec != spec {
                continue;
            }
            if other.group == hotkey.group {
                same.push((other_index, other));
            } else {
                cross.push((other_index, other));
            }
        }
        if !same.is_empty() {
            let names: Vec<String> = same
                .iter()
                .map(|(other_index, other)| peer_text(other, &specs[*other_index]))
                .collect();
            let reason = format!("与应用内热键冲突：与同组{}重复", names.join("、"));
            conflicts.push(conflict(
                ConflictKind::Duplicate,
                hotkey,
                &chord,
                &display,
                reason,
                peers(&same, &specs),
            ));
        }
        if !cross.is_empty() {
            let names: Vec<String> = cross
                .iter()
                .map(|(other_index, other)| {
                    format!(
                        "{}「{}」（{}）",
                        other.group.label(),
                        other.label,
                        specs[*other_index]
                            .as_ref()
                            .map(Spec::display)
                            .unwrap_or_default()
                    )
                })
                .collect();
            let reason = format!("与应用内热键冲突：与{}重复", names.join("、"));
            conflicts.push(conflict(
                ConflictKind::Cross,
                hotkey,
                &chord,
                &display,
                reason,
                peers(&cross, &specs),
            ));
        }
    }
    conflicts
}

fn conflict(
    kind: ConflictKind,
    hotkey: &NamedHotkey,
    chord: &str,
    display: &str,
    reason: String,
    others: Vec<HotkeyPeer>,
) -> HotkeyConflict {
    HotkeyConflict {
        kind,
        id: hotkey.id.clone(),
        label: hotkey.label.clone(),
        group: hotkey.group,
        chord: chord.to_string(),
        display: display.to_string(),
        reason,
        others,
    }
}

fn peer_text(other: &NamedHotkey, spec: &Option<Spec>) -> String {
    let display = spec.as_ref().map(Spec::display).unwrap_or_default();
    format!("「{}」（{}）", other.label, display)
}

fn peers(entries: &[(usize, &NamedHotkey)], specs: &[Option<Spec>]) -> Vec<HotkeyPeer> {
    entries
        .iter()
        .map(|(other_index, other)| HotkeyPeer {
            id: other.id.clone(),
            label: other.label.clone(),
            group: other.group,
            display: specs[*other_index]
                .as_ref()
                .map(Spec::display)
                .unwrap_or_default(),
        })
        .collect()
}

/// 矩阵中某个热键的应用内冲突（duplicate / cross）原因（按顺序第一条）。
pub fn in_app_conflict_reason<'a>(conflicts: &'a [HotkeyConflict], id: &str) -> Option<&'a str> {
    conflicts
        .iter()
        .find(|conflict| {
            conflict.id == id
                && matches!(conflict.kind, ConflictKind::Duplicate | ConflictKind::Cross)
        })
        .map(|conflict| conflict.reason.as_str())
}

/// 只保留涉及某个热键的冲突（候选键位预检用）。
pub fn conflicts_for(hotkeys: &[NamedHotkey], id: &str) -> Vec<HotkeyConflict> {
    conflict_matrix(hotkeys)
        .into_iter()
        .filter(|conflict| conflict.id == id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_snip() -> SnipHotkeys {
        SnipHotkeys::default()
    }

    fn default_clipboard() -> ClipboardHotkey {
        ClipboardHotkey::default()
    }

    #[test]
    fn reserved_keys_cover_contract_list_with_chinese_reasons() {
        for spec in [
            "meta+space",
            "alt+meta+space",
            "shift+meta+3",
            "shift+meta+4",
            "shift+meta+5",
            "ctrl+meta+q",
            "meta+tab",
            "meta+h",
            "meta+m",
            "meta+q",
            "meta+w",
            "meta+,",
            "meta+c",
            "meta+v",
            "meta+x",
            "meta+z",
            "meta+a",
            "meta+s",
            "meta+f",
            "meta+o",
            "meta+p",
            "meta+t",
            "meta+n",
            "meta+r",
        ] {
            let reason = reserved_reason(spec).unwrap_or_else(|| panic!("{spec} 应是系统保留键"));
            assert!(
                reason.contains("macOS"),
                "{spec} 原因应为中文说明：{reason}"
            );
        }
        assert!(reserved_reason("cmd+space").unwrap().contains("Spotlight"));
        assert!(reserved_reason("Command+Shift+3")
            .unwrap()
            .contains("截取整个屏幕"));
        assert!(reserved_reason("control+command+q")
            .unwrap()
            .contains("锁定屏幕"));
        assert!(
            reserved_reason("ctrl+shift+s").is_none(),
            "默认截图键不是保留键"
        );
        assert!(
            reserved_reason("alt+meta+v").is_none(),
            "默认剪贴板键不是保留键"
        );
        assert!(reserved_reason("hyper+x").is_none());
        assert!(reserved_reason("").is_none());
    }

    #[test]
    fn default_configuration_has_no_conflicts() {
        let list = configured_hotkeys(&default_snip(), &default_clipboard());
        assert_eq!(list.len(), 7, "剪贴板呼出 + 截图 6 键");
        assert_eq!(list[0].id, "clipboard");
        assert_eq!(list[0].group, HotkeyGroup::Clipboard);
        assert_eq!(list[1].id, "region");
        assert_eq!(list[6].id, "pin");
        assert!(conflict_matrix(&list).is_empty(), "默认 7 键无冲突");
    }

    #[test]
    fn within_group_duplicate_is_reported_for_both_sides() {
        let snip = SnipHotkeys {
            window: "ctrl+shift+s".into(),
            ..default_snip()
        };
        let list = configured_hotkeys(&snip, &default_clipboard());
        let conflicts = conflict_matrix(&list);
        let duplicates: Vec<&HotkeyConflict> = conflicts
            .iter()
            .filter(|conflict| conflict.kind == ConflictKind::Duplicate)
            .collect();
        assert_eq!(duplicates.len(), 2, "重复双方各一条");
        let window = duplicates
            .iter()
            .find(|conflict| conflict.id == "window")
            .expect("window 重复");
        assert_eq!(window.group, HotkeyGroup::Snip);
        assert_eq!(window.chord, "ctrl+shift+s");
        assert_eq!(window.display, "⌃⇧S");
        assert!(
            window.reason.contains("与应用内热键冲突"),
            "{}",
            window.reason
        );
        assert!(window.reason.contains("区域截图"), "{}", window.reason);
        assert_eq!(window.others.len(), 1);
        assert_eq!(window.others[0].id, "region");
        assert_eq!(window.others[0].display, "⌃⇧S");
        let region = duplicates
            .iter()
            .find(|conflict| conflict.id == "region")
            .expect("region 也被点名");
        assert_eq!(region.others[0].id, "window");
    }

    #[test]
    fn cross_group_duplicate_between_clipboard_and_snip_is_cross() {
        let snip = default_snip();
        let clipboard = ClipboardHotkey {
            modifiers: vec!["ctrl".into(), "shift".into()],
            key: "s".into(),
        };
        let list = configured_hotkeys(&snip, &clipboard);
        let conflicts = conflict_matrix(&list);
        let cross: Vec<&HotkeyConflict> = conflicts
            .iter()
            .filter(|conflict| conflict.kind == ConflictKind::Cross)
            .collect();
        assert_eq!(cross.len(), 2, "跨组冲突双方各一条");
        let clipboard_conflict = cross
            .iter()
            .find(|conflict| conflict.id == "clipboard")
            .expect("剪贴板冲突");
        assert_eq!(clipboard_conflict.group, HotkeyGroup::Clipboard);
        assert_eq!(clipboard_conflict.display, "⌃⇧S");
        assert!(
            clipboard_conflict.reason.contains("截图「区域截图」"),
            "{}",
            clipboard_conflict.reason
        );
        assert_eq!(clipboard_conflict.others[0].id, "region");
        let region_conflict = cross
            .iter()
            .find(|conflict| conflict.id == "region")
            .expect("区域截图冲突");
        assert!(
            region_conflict.reason.contains("剪贴板「剪贴板呼出」"),
            "{}",
            region_conflict.reason
        );
    }

    #[test]
    fn reserved_chord_is_reported_even_when_shared() {
        let snip = SnipHotkeys {
            pin: "meta+shift+3".into(),
            ocr: "meta+shift+3".into(),
            ..default_snip()
        };
        let conflicts = conflicts_for(&configured_hotkeys(&snip, &default_clipboard()), "pin");
        assert!(conflicts
            .iter()
            .any(|conflict| conflict.kind == ConflictKind::Reserved
                && conflict.reason.contains("截取整个屏幕")));
        assert!(conflicts
            .iter()
            .any(|conflict| conflict.kind == ConflictKind::Duplicate
                && conflict.reason.contains("识别文字")));
    }

    #[test]
    fn blank_snip_chord_falls_back_to_default_for_collision() {
        let snip = SnipHotkeys {
            window: String::new(),
            ocr: "ctrl+shift+w".into(),
            ..default_snip()
        };
        let conflicts = conflict_matrix(&configured_hotkeys(&snip, &default_clipboard()));
        assert!(conflicts.iter().any(|conflict| conflict.id == "window"
            && conflict.kind == ConflictKind::Duplicate
            && conflict.reason.contains("识别文字")));
    }

    #[test]
    fn invalid_chords_are_skipped_without_panicking() {
        let snip = SnipHotkeys {
            region: "ctrl+shift+".into(),
            window: "not a chord".into(),
            ..default_snip()
        };
        let conflicts = conflict_matrix(&configured_hotkeys(&snip, &default_clipboard()));
        assert!(conflicts.is_empty());
    }

    #[test]
    fn ui_mirror_table_matches_core() {
        let mirror = include_str!("../../../../ui/src/lib/settings/hotkey.ts");
        for (chord, reason) in RESERVED_KEYS {
            let needle = format!("\"{chord}\": \"{reason}\"");
            assert!(mirror.contains(&needle), "ui hotkey.ts 缺少镜像项 {needle}");
        }
    }
}
