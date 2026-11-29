//! # weaveui
//!
//! 本分支以 `docs/WIDGET-DOM.md` 为权威规格：DOM 是结构、样式、原语状态与几何的
//! 唯一真源；业务组件实现 `widget::Component`，持不透明的 `dom::Element` 句柄直写 DOM，
//! 没有声明树、没有 reconcile、没有 key。
//!
//! 分层：`widget`（组件 / 控件 / 句柄）→ `dom`（节点 / 写 API / 失效 / 原语行为）→
//! `runtime`（帧流水线）→ 底座 `geom`（kurbo f64）/ `layout` / `text`（独占 parley）/
//! `render`（IR + 光栅后端）/ `scene`（DOM → 场景）/ `platform`。
//!

#![forbid(unsafe_code)]

pub mod dom;
pub mod editor;
pub mod geom;
pub mod id;
pub mod layout;
/// XML 描述 UI + ViewModel 绑定（`docs/XML-MVVM.md`）。
#[cfg(feature = "markup")]
pub mod markup;
#[cfg(feature = "winit")]
pub mod platform;
pub mod render;
pub mod runtime;
pub mod scene;
pub mod text;
pub mod widget;
/// 窗口概念：窗口参数、票据、launcher 抽象（`docs/XML-MVVM.md`）。
pub mod window;
#[cfg(feature = "markup")]
pub use weaveui_macros::view_model;
