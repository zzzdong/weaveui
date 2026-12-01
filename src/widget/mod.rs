//! 组件层：调用者只感知这一层。
//!
//! - [`Component`] 是**用户唯一实现面**：`build` 里建一次 DOM 子树，之后在事件 /
//!   命令 / tick 里经 [`Ctx`] 直接改节点——没有声明树，也没有每帧 diff；
//! - [`WidgetTree`] 持有跨帧存活的运行时单元与业务状态；内部契约 `Widget` 不导出，
//!   由 `ComponentAdapter` 把每个 `Component` 包成一个 `Widget`（一套生命周期、一棵树）；
//! - [`CommandRouter`] 把原语上报的命令投给归属实例，并管理定时器；
//! - [`UiTheme`] 是 **TDesign token 表**：浅色 / 深色是同一张表的两套值，控件按 token
//!   取值、构建期解析进 `Style`，绘制层不认主题。

// 控件构造的常见写法是「默认值 + 覆盖几个字段」，拆成 `LayoutStyle` / `VisualStyle`
// 之后这条 lint 会要求改写成结构体更新语法，反而把字段顺序埋进大括号里。
#![allow(clippy::field_reassign_with_default)]

mod alert;
mod arena;
mod avatar;
mod badge;
mod breadcrumb;
mod button;
mod card;
mod center;
mod checkbox;
mod collapse;
mod column;
mod component;
mod container;
mod ctx;
mod divider;
mod empty;
mod grid;
mod input_number;
mod link;
mod list;
mod loading;
mod menu_bar;
mod menu_item;
mod message;
mod pagination;
mod progress;
mod radio_group;
mod router;
mod row;
mod scroll;
mod select;
mod shortcuts;
mod slider;
mod space;
mod statistic;
mod steps;
mod switch;
mod tabs;
mod tag;
mod text;
mod text_field;
mod theme;
mod tree;
mod tree_view;
mod ui;
mod util;
mod virtual_list;

pub use alert::{Alert, AlertTheme};
pub use avatar::Avatar;
pub use badge::Badge;
pub use breadcrumb::Breadcrumb;
pub use button::{Button, ButtonVariant};
pub use card::Card;
pub use center::Center;
pub use checkbox::Checkbox;
pub use collapse::Collapse;
pub use column::Column;
pub use component::Component;
#[cfg(feature = "markup")]
pub(crate) use ctx::StyleMsg;
pub use ctx::{Ctx, OverlayHandle, WidgetHandle};
pub use divider::Divider;
pub use empty::Empty;
pub use grid::Grid;
pub use input_number::InputNumber;
pub use link::Link;
pub use list::List;
pub use loading::Loading;
pub use menu_bar::{MenuBar, MenuBarAction};
pub use menu_item::{MenuItem, MenuItemAction};
pub use message::{Message, MessageAction, MessageTheme};
pub use pagination::Pagination;
pub use progress::Progress;
pub use radio_group::RadioGroup;
pub use router::{CommandRouter, RouteReport};
pub use row::Row;
pub use scroll::Scroll;
pub use select::Select;
pub use slider::Slider;
pub use space::Space;
pub use statistic::Statistic;
pub use steps::Steps;
pub use switch::Switch;
pub use tabs::{Tabs, TabsTheme};
pub use tag::Tag;
pub use text::Text;
pub use text_field::TextField;
pub use theme::{
    BgToken, BorderToken, ColorToken, ControlHeight, ControlTone, Family, FontToken, MiscToken, PaddingLr, PaddingTb,
    RadiusToken, Ramp, Shade, ShadowToken, SizeToken, TextStyle, TextToken, ThemeMode, Token, TokenValue, Tokens,
    ToneColors, UiTheme,
};
pub use tree::WidgetTree;
pub use tree_view::{Tree, TreeAction, TreeNode};
pub use ui::UiRuntime;
pub use virtual_list::{VirtualList, VirtualListAction};
