//! 平台层：winit 事件循环 + softbuffer 上屏。
//!
//! `--no-default-features` 时整个模块消失，用自实现的 `PlatformHost` 也能离屏运行。

#[cfg(feature = "winit")]
pub mod winit;

/// 窗口概念对平台用户也可见（与 winit 是否打开无关）。
pub use crate::window::{WindowBuilder, WindowLauncher, WindowOptions, WindowSlot, WindowTicket};
#[cfg(feature = "winit")]
pub use winit::{AppHandler, Host, WindowContext, WindowId, WindowOpener, run, run_app};
