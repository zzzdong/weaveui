//! DOM 层：结构、样式、原语状态与几何的**唯一真源**。
//!
//! - [`Node`] 是保留式节点：`data` / `style` / `state` / `layout` / 父子 / 归属；
//! - [`State`] 由原语行为独占更新；
//! - [`Effect`] / [`Wake`] / [`RawEvent`] 是纯值，本层不认识渲染、平台与命令队列；
//! - [`Env`] 由本层定义、上层实现，让原语行为可以脱离渲染后端单测。
//!
//! 写入只有一条路径：Widget 经 `Ctx` 调 [`Dom`] 的写 API，`Dom` 在写入点判定失效并
//! 累积到 [`Invalidations`]。没有声明树，也没有每帧 diff。
//!
//! 本模块只依赖 `geom`、`id` 与纯值类型，不得出现 `crate::scene` / `crate::layout` /
//! `crate::widget` / `crate::runtime` / `crate::platform` 的引用。

pub mod behavior;

mod change;
mod data;
mod effect;
mod env;
mod event;
mod handle;
mod hit;
pub mod icon;
pub mod image;
mod interaction;
mod invalidate;
mod layout;
pub mod overlay;
pub mod scrollbar;
pub mod slider;
mod state;
mod store;
mod style;

pub use crate::id::WidgetId;
pub use change::StyleChange;
pub use data::{ImageFit, ImageQuality, Kind, NodeData, ScrollAxis, ScrollbarDecl, ScrollbarVisibility, SliderSpec};
pub use effect::{Effect, Wake};
pub use env::{Env, NoEnv};
pub use event::{
    AuxButton, DragPayload, EditAction, EventFlow, KEY_ESCAPE, KEY_TAB, PointerButton, RawCommand, RawEventKind,
    UiEvent, UiEventKind,
};
pub use handle::Element;
pub use hit::{SceneHit, hit_scene, world_to_local};
pub use icon::{Icon, IconGeometry};
pub use image::ImageData;
pub use interaction::{Cursor, PointerEvents};
pub use invalidate::Change;
pub use layout::Layout;
pub use overlay::{DismissPolicy, OverlayAlign, OverlayEntry, OverlaySide, OverlaySpec, Placement};
pub use state::{
    InputSnapshot, InputState, PrimitiveState, ScrollDrag, ScrollState, SliderState, State, TextShape, TextState,
};
pub use store::{Dom, Invalidations, Node, Removed};
pub use style::{
    AlignContent, AlignItems, AlignSelf, Display, FlexDirection, FlexWrap, FontSpec, GridItem, GridTrackSize,
    GridTracks, JustifyContent, LayoutStyle, Length, PositionType, ShadowLayer, ShadowSpec, Style, StyleRef, TextAlign,
    TextVerticalAnchor, Transition, TransitionEasing, VisualStyle,
};
