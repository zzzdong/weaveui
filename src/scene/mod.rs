//! 场景层：实体表 → `crate::render::Scene` → 区域光栅化 → 持久帧缓冲（`render::Pixmap`）。
//!
//! 绘制集：背景 / 圆角 / 边框、Text（复用测量排版）、TextInput（占位、选区、IME
//! 组合串与下划线、插入符、内容盒 clip）与 ScrollView（视口 clip 与滚动条）。
//! 插入符的闪烁相位由调用方以 [`CaretPhase`] 传入，场景层不做时间。

mod backend;

pub mod build;
pub mod render;

pub use crate::render::Pixmap as FrameBuffer;
pub use backend::{Renderer, VelloRenderer};
pub use build::{BuiltScene, CaretPhase, build_scene};
pub use render::{RenderStats, SceneRenderer};
