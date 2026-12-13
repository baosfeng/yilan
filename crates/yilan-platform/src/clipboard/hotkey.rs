//! 全局快捷键规格：解析、展示与注册端口。
//!
//! 具体注册由 desktop 层用 tauri-plugin-global-shortcut 完成。

use yilan_core::clipboard::Hotkey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyModifier {
    Alt,
    Meta,
    Ctrl,
    Shift,
}

impl HotkeyModifier {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "alt" | "option" | "opt" => Some(Self::Alt),
            "meta" | "cmd" | "command" | "super" => Some(Self::Meta),
            "ctrl" | "control" => Some(Self::Ctrl),
            "shift" => Some(Self::Shift),
            _ => None,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Alt => "⌥",
            Self::Meta => "⌘",
            Self::Ctrl => "⌃",
            Self::Shift => "⇧",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: Vec<HotkeyModifier>,
    pub key: String,
}

impl HotkeySpec {
    /// 从设置解析；未知修饰键丢弃，缺 key 返回 None。
    pub fn parse(hotkey: &Hotkey) -> Option<Self> {
        let key = hotkey.key.trim().to_ascii_lowercase();
        if key.is_empty() {
            return None;
        }
        let mut modifiers: Vec<HotkeyModifier> = hotkey
            .modifiers
            .iter()
            .filter_map(|value| HotkeyModifier::parse(value))
            .collect();
        modifiers.sort_by_key(|modifier| *modifier as u8);
        modifiers.dedup();
        Some(Self { modifiers, key })
    }

    /// 展示串，例如 ⌥⌘V。
    pub fn label(&self) -> String {
        let mut out: String = self.modifiers.iter().map(|item| item.symbol()).collect();
        out.push_str(&self.key.to_ascii_uppercase());
        out
    }
}

/// 注册端口：desktop 层实现，失败不重试、不崩溃。
pub trait HotkeyPort {
    fn register(&self, spec: &HotkeySpec) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey_parses_and_renders() {
        let spec = HotkeySpec::parse(&Hotkey::default()).expect("默认快捷键");
        assert_eq!(spec.key, "v");
        assert_eq!(spec.modifiers, [HotkeyModifier::Alt, HotkeyModifier::Meta]);
        assert_eq!(spec.label(), "⌥⌘V");
    }

    #[test]
    fn unknown_modifiers_are_dropped_and_empty_key_rejected() {
        let hotkey = Hotkey {
            modifiers: vec!["alt".to_string(), "hyper".to_string()],
            key: " v ".to_string(),
        };
        let spec = HotkeySpec::parse(&hotkey).unwrap();
        assert_eq!(spec.modifiers, [HotkeyModifier::Alt]);
        let empty = Hotkey {
            modifiers: vec!["alt".to_string()],
            key: "  ".to_string(),
        };
        assert!(HotkeySpec::parse(&empty).is_none());
    }
}
