//! 组件层：调用者只感知这一层。
//!
//! 目录分工：
//!
//! - 本层（`widget/`）是**框架**：[`Ctx`] 与内部契约 `Widget`（`ctx`）、实例树
//!   [`WidgetTree`]（`tree`）、命令路由 [`CommandRouter`]（`router`）、运行时
//!   [`UiRuntime`]（`ui`）、实例发号（`arena`）、用户面 [`Component`]（`component`）、
//!   [`UiTheme`]（`theme`）与 `Ctx` 的构造语法糖（`shortcuts`）；
//! - `widget/controls/` 是**具体控件**（`Button` / `Tabs` / `Text` …），只依赖
//!   `ctx` / `theme` 与 `controls::util`，框架不认识任何一个控件；
//! - [`Component`] 是**用户唯一实现面**：`build` 里建一次 DOM 子树，之后在事件 /
//!   命令 / tick 里经 [`Ctx`] 直接改节点——没有声明树，也没有每帧 diff；
//! - 内部契约 `Widget` 不导出，由 `ComponentAdapter` 把每个 `Component` 包成一个
//!   `Widget`（一套生命周期、一棵树）；
//! - [`UiTheme`] 是 **TDesign token 表**：浅色 / 深色是同一张表的两套值，控件按 token
//!   取值、构建期解析进 `Style`，绘制层不认主题。

// 控件构造的常见写法是「默认值 + 覆盖几个字段」，拆成 `LayoutStyle` / `VisualStyle`
// 之后这条 lint 会要求改写成结构体更新语法，反而把字段顺序埋进大括号里。
#![allow(clippy::field_reassign_with_default)]

mod arena;
mod component;
pub mod controls;
mod ctx;
mod mailbox;
mod router;
mod shortcuts;
mod theme;
mod tree;
mod ui;

pub use component::Component;
pub use controls::*;
pub use ctx::{Ctx, OverlayHandle, WidgetHandle};
pub use mailbox::Mailbox;
pub use router::{CommandRouter, RouteReport};
pub use theme::{
    BgToken, BorderToken, ColorToken, ControlHeight, ControlTone, Family, FontToken, MiscToken, PaddingLr, PaddingTb,
    RadiusToken, Ramp, Shade, ShadowToken, SizeToken, TextStyle, TextToken, ThemeMode, Token, TokenValue, Tokens,
    ToneColors, UiTheme,
};
pub use tree::WidgetTree;
pub use ui::UiRuntime;
