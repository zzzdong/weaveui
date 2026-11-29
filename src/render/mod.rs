//! 渲染层：自包含场景 IR + 光栅后端。
//!
//! 分工是单向的：
//!
//! - [`ir`] 是跨后端共享的场景描述（矩形 / 路径 / 文本 / 图片 / 图层 / 裁剪 /
//!   变换 / 滤镜 / 混合），**不含任何具体后端类型**；
//! - [`backend`] 定义 Canvas API 风格的 [`backend::Renderer`] trait 与默认遍历
//!   （稳定 z 序、Layer、Group、scope 的 push/pop）；
//! - [`cpu`] 是 vello_cpu 实现：[`cpu::VelloPixmapRenderer`] 只光栅化指定区域并
//!   产出 [`Pixmap`] 补丁；
//! - [`Pixmap`] 是 RGBA8 位图，同时用作持久帧缓冲（`scene::FrameBuffer` 是它的别名）。
//!
//! ## 预留 vello_gpu
//!
//! 后端边界就是 [`backend::Renderer`]：一个后端只需要实现原子绘制方法与
//! `render_scene_region`。后续 GPU 后端（vello / wgpu）应作为 `render::gpu` 实现同一
//! trait，把场景渲染到 GPU 纹理后读回 `Pixmap` 补丁；`scene` / `runtime` 只认识
//! [`backend::Renderer`] 与 [`Pixmap`]，不需要改动。
//!
//! ## 几何与颜色
//!
//! IR 直接使用 [`crate::geom`] 的 kurbo `f64` 类型与 8 位 RGBA [`crate::geom::Color`]，
//! 与 vello / parley 内部同版本，不需要 f32/f64 两套坐标。

pub mod backend;
pub mod cpu;
pub mod ir;
mod pixmap;
mod sketch_fill;

pub use backend::{Renderer, VelloPixmapRenderer};
pub use ir::{
    BlendMode, Clip, ColorMatrix, CornerRadii, Element, Fill, FillStrokeStyle, Filter, GradientSpread, GradientStop,
    ImageFill, ImageQuality, Layer, LineCap, LineJoin, LinearGradient, Mask, NodeKind, NodeScope, ObjectFit,
    RadialGradient, Scene, SceneImage, SceneNode, SketchFill, SketchFillStyle, Stroke, SweepGradient,
};
pub use pixmap::Pixmap;
