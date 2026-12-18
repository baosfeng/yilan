//! 贴图内容（文本 / 文件图标）的平台渲染。
//!
//! 平台差异只在这个模块内部 cfg；业务层（desktop）只调用稳定接口。

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{prefers_dark, render_file_icon, render_text};

#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
pub use other::{prefers_dark, render_file_icon, render_text};
