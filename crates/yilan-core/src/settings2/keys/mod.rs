//! 设置 v2 键表：契约 §2 的 76 行逐行对应 + 每个键的类型 / 默认值 / 分段。
//!
//! 键名一经冻结不改（契约 §3 规则 4）；`CONTRACT_ROWS` 与 `KEYS` 互为完整性约束：
//! 每个键必须被某一行覆盖，每个有键的行必须至少匹配一个键。

use super::Section;

/// 默认值在模型里的存放位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    /// `settings.json` v2。
    Json,
    /// SQLite（凭据密文 / 老 setting 表）。
    Sqlite,
    /// 只读文件或系统态，不是用户设置。
    File,
    /// 运行态，白名单排除、不参与迁移（契约 §4.3）。
    Runtime,
}

/// 值类型；`Enum` 带合法值白名单。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Bool,
    Int,
    Float,
    Text,
    Enum(&'static [&'static str]),
    List,
    Map,
    Secret,
    File,
}

/// 默认值；`Map` / `Secret` 分别是空对象 / 空值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyDefault {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(&'static str),
    List(&'static [&'static str]),
    Map,
    Secret,
    File(&'static str),
}

impl KeyDefault {
    /// 序列化为 JSON；用于「每个键的默认值可序列化」与模型默认值比对。
    pub fn to_json(self) -> serde_json::Value {
        match self {
            KeyDefault::Bool(value) => serde_json::Value::Bool(value),
            KeyDefault::Int(value) => serde_json::Value::from(value),
            KeyDefault::Float(value) => serde_json::Value::from(value),
            KeyDefault::Text(value) | KeyDefault::File(value) => {
                serde_json::Value::String(value.to_string())
            }
            KeyDefault::List(values) => serde_json::Value::Array(
                values
                    .iter()
                    .map(|value| serde_json::Value::String((*value).to_string()))
                    .collect(),
            ),
            KeyDefault::Map => serde_json::Value::Object(serde_json::Map::new()),
            KeyDefault::Secret => serde_json::Value::Null,
        }
    }

    /// 默认值是否符合键的类型（含枚举白名单）。
    pub fn matches_kind(self, kind: KeyKind) -> bool {
        match (self, kind) {
            (KeyDefault::Bool(_), KeyKind::Bool) => true,
            (KeyDefault::Int(_), KeyKind::Int) => true,
            (KeyDefault::Float(_), KeyKind::Float) => true,
            (KeyDefault::Text(_), KeyKind::Text) => true,
            (KeyDefault::File(_), KeyKind::File) => true,
            (KeyDefault::List(_), KeyKind::List) => true,
            (KeyDefault::Map, KeyKind::Map) => true,
            (KeyDefault::Secret, KeyKind::Secret) => true,
            (KeyDefault::Text(value), KeyKind::Enum(allowed)) => allowed.contains(&value),
            _ => false,
        }
    }
}

/// 单位；时长统一毫秒（任务硬约束），容量用字节。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Ms,
    Bytes,
    Mb,
    Percent,
    Ratio,
}

/// 单个设置键的定义。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyDef {
    pub path: &'static str,
    pub kind: KeyKind,
    pub default: KeyDefault,
    pub section: Section,
    /// 契约 §2 的行号（1–76）。
    pub row: u8,
    pub storage: Storage,
    pub unit: Unit,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl KeyDef {
    pub fn is_wildcard(&self) -> bool {
        self.path.contains('<')
    }

    pub fn is_runtime(&self) -> bool {
        self.storage == Storage::Runtime
    }

    pub fn is_writable(&self) -> bool {
        self.storage == Storage::Json
    }

    /// 默认值是否落在夹紧区间内（数值键）。
    pub fn default_in_bounds(&self) -> bool {
        let value = match self.default {
            KeyDefault::Int(value) => value as f64,
            KeyDefault::Float(value) => value,
            _ => return true,
        };
        let above = self.min.is_none_or(|min| value >= min);
        let below = self.max.is_none_or(|max| value <= max);
        above && below
    }
}

const fn key(
    path: &'static str,
    kind: KeyKind,
    default: KeyDefault,
    section: Section,
    row: u8,
) -> KeyDef {
    KeyDef {
        path,
        kind,
        default,
        section,
        row,
        storage: Storage::Json,
        unit: Unit::None,
        min: None,
        max: None,
    }
}

const fn stored(mut key: KeyDef, storage: Storage) -> KeyDef {
    key.storage = storage;
    key
}

const fn ranged(mut key: KeyDef, unit: Unit, min: f64, max: f64) -> KeyDef {
    key.unit = unit;
    key.min = Some(min);
    key.max = Some(max);
    key
}

const fn runtime(key: KeyDef) -> KeyDef {
    stored(key, Storage::Runtime)
}

mod rows;
mod table;

#[cfg(test)]
mod tests;

pub use rows::{ContractRow, CONTRACT_ROWS};
pub use table::KEYS;

// 分段简写：让每条键在源码里保持一行（键表本身就是规格）。
pub(super) const GEN: Section = Section::General;
pub(super) const APP: Section = Section::Appearance;
pub(super) const CLIP: Section = Section::Clipboard;
pub(super) const SNIP: Section = Section::Snip;
pub(super) const XFER: Section = Section::Transfer;
pub(super) const TOK: Section = Section::Token;
pub(super) const BILL: Section = Section::Billing;
pub(super) const NOTE: Section = Section::Notify;
pub(super) const SYS: Section = Section::System;
pub(super) const ABOUT: Section = Section::About;

const fn b(path: &'static str, default: bool, section: Section, row: u8) -> KeyDef {
    key(path, KeyKind::Bool, KeyDefault::Bool(default), section, row)
}

const fn t(path: &'static str, default: &'static str, section: Section, row: u8) -> KeyDef {
    key(path, KeyKind::Text, KeyDefault::Text(default), section, row)
}

const fn e(
    path: &'static str,
    allowed: &'static [&'static str],
    default: &'static str,
    section: Section,
    row: u8,
) -> KeyDef {
    key(
        path,
        KeyKind::Enum(allowed),
        KeyDefault::Text(default),
        section,
        row,
    )
}

const fn l(
    path: &'static str,
    values: &'static [&'static str],
    section: Section,
    row: u8,
) -> KeyDef {
    key(path, KeyKind::List, KeyDefault::List(values), section, row)
}

const fn m(path: &'static str, section: Section, row: u8) -> KeyDef {
    key(path, KeyKind::Map, KeyDefault::Map, section, row)
}

const fn i(
    path: &'static str,
    default: i64,
    min: i64,
    max: i64,
    section: Section,
    row: u8,
) -> KeyDef {
    ranged(
        key(path, KeyKind::Int, KeyDefault::Int(default), section, row),
        Unit::None,
        min as f64,
        max as f64,
    )
}

const fn ims(
    path: &'static str,
    default: i64,
    min: i64,
    max: i64,
    section: Section,
    row: u8,
) -> KeyDef {
    ranged(
        key(path, KeyKind::Int, KeyDefault::Int(default), section, row),
        Unit::Ms,
        min as f64,
        max as f64,
    )
}

const fn ibytes(
    path: &'static str,
    default: i64,
    min: i64,
    max: i64,
    section: Section,
    row: u8,
) -> KeyDef {
    ranged(
        key(path, KeyKind::Int, KeyDefault::Int(default), section, row),
        Unit::Bytes,
        min as f64,
        max as f64,
    )
}

const fn f(
    path: &'static str,
    default: f64,
    min: f64,
    max: f64,
    section: Section,
    row: u8,
) -> KeyDef {
    ranged(
        key(
            path,
            KeyKind::Float,
            KeyDefault::Float(default),
            section,
            row,
        ),
        Unit::None,
        min,
        max,
    )
}

const fn fratio(
    path: &'static str,
    default: f64,
    min: f64,
    max: f64,
    section: Section,
    row: u8,
) -> KeyDef {
    ranged(
        key(
            path,
            KeyKind::Float,
            KeyDefault::Float(default),
            section,
            row,
        ),
        Unit::Ratio,
        min,
        max,
    )
}

const fn fpct(
    path: &'static str,
    default: f64,
    min: f64,
    max: f64,
    section: Section,
    row: u8,
) -> KeyDef {
    ranged(
        key(
            path,
            KeyKind::Float,
            KeyDefault::Float(default),
            section,
            row,
        ),
        Unit::Percent,
        min,
        max,
    )
}

const fn secret(path: &'static str, section: Section, row: u8) -> KeyDef {
    stored(
        key(path, KeyKind::Secret, KeyDefault::Secret, section, row),
        Storage::Sqlite,
    )
}

const fn file(path: &'static str, default: &'static str, section: Section, row: u8) -> KeyDef {
    stored(
        key(path, KeyKind::File, KeyDefault::File(default), section, row),
        Storage::File,
    )
}

/// 全部键（供完整性测试与设置页枚举）。
pub fn all_keys() -> &'static [KeyDef] {
    KEYS
}

/// 按路径精确查键。
pub fn key_by_path(path: &str) -> Option<&'static KeyDef> {
    KEYS.iter().find(|key| key.path == path)
}

/// 运行态键：白名单排除、不参与迁移（契约 §4.3）。
pub const RUNTIME_KEYS: &[&str] = &[
    "clipboard.pausedUntil",
    "clipboard.lastExternalBundleID",
    "clipboard.hasGuidedAccess",
    "transfer.autoAccept.windowStart",
    "update.lastCheckAt",
];

/// 运行态键前缀（`snip.lastSelection*` 一族）。
pub const RUNTIME_PREFIXES: &[&str] = &["snip.lastSelection"];

/// 有键但契约明确不迁的键（§4.3 第 5 条）。
pub const NOT_MIGRATED_KEYS: &[&str] = &["menuBar.template"];

/// 已废弃、不迁也不读的前缀（`transfer.sound.*`）。
pub const DEPRECATED_PREFIXES: &[&str] = &["transfer.sound."];

/// 是否为运行态键（精确名单 + 前缀 + 键表标记）。
pub fn is_runtime_key(path: &str) -> bool {
    RUNTIME_KEYS.contains(&path)
        || RUNTIME_PREFIXES
            .iter()
            .any(|prefix| path.starts_with(prefix))
        || key_by_path(path).is_some_and(KeyDef::is_runtime)
}

/// 是否允许从旧数据迁入 v2。
pub fn is_migratable_key(path: &str) -> bool {
    !is_runtime_key(path)
        && !NOT_MIGRATED_KEYS.contains(&path)
        && !DEPRECATED_PREFIXES
            .iter()
            .any(|prefix| path.starts_with(prefix))
}
