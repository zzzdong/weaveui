//! XML 描述 UI + ViewModel 绑定底座（规格见 `docs/DESIGN.md` §9）。
//!
//! 本模块只做两件事：
//!
//! 1. 把 XML **一次性**物化成 DOM 子树——标签就是现有控件的构造函数，
//!    属性是构造参数 / `Style` 字段 / 绑定占位（[`build`]）；
//! 2. 给绑定层一个统一句柄 [`Control`]：五种写入（文本 / 字符串 / 数值 / 布尔 / 显隐）
//!    加事件转发与主题重放。
//!
//! 更新语义仍是 retained：物化之后所有变化都由 Widget 经 `Ctx` 直接写到节点上，
//! 没有声明树、没有每帧 diff、没有依赖追踪。依赖方向：`markup → widget/dom`，
//! `widget` / `dom` 不得反向依赖本模块。

mod build;
mod command;
mod control;
mod custom;
mod list;
mod reactive;
mod style;

pub use build::{Action, Built, build, build_in, dialog_spec};
pub use command::CommandFlow;
pub use control::{Control, ControlValue, Structural, WidgetHandle};
pub use custom::{CustomFactory, CustomWidget, register_custom, unregister_custom};
pub use list::{ListBinder, RowKey, RowView};
pub use reactive::Ref;
pub use style::apply_attrs;
