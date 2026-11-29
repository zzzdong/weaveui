//! 调度层：把 Widget、协调、原语行为与平台宿主串成一帧。
//!
//! 帧流水线经 `layout::LayoutEngine` / `render::Renderer` 两个 trait 注入后端；
//! 默认就是真实的 flex 布局与 `render::cpu`（vello_cpu）区域光栅化，没有占位实现或第二套路径。
//! 浮层的交互策略在 `overlay` 模块，主循环只按动作派发。

mod caret;
mod damage;
mod drag;
mod env;
mod frame;
mod host;
mod input;
mod measure;
mod overlay;
mod tooltip;

pub use crate::scene::FrameBuffer;
pub use damage::Damage;
pub use frame::{FrameReport, Runtime};
pub use host::{NoHost, PlatformHost};
