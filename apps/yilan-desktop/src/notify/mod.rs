//! 通知层：事件表来自 core，投递与节流在这里（契约 §5）。
//!
//! 额度提醒（M5 四类）从 `billing/notify.rs` 收敛进 [`deliver`]，对外签名保持 `deliver(app, events)`。

pub mod deliver;
pub mod sounds;

pub use deliver::Notifier;
