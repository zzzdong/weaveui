//! 具体控件：一个文件一个控件，统一从这里对外重导出。
//!
//! 控件只依赖框架的 [`crate::widget::ctx`] / [`crate::widget::theme`] 与
//! [`util`]（`font_spec` / `clamp_ratio`）；框架（`tree` / `router` / `ui` …）不认识
//! 具体控件。新增控件只需在本文件挂一行 `mod` + 一行 `pub use`。

mod alert;
mod avatar;
mod badge;
mod breadcrumb;
mod button;
mod card;
mod center;
mod checkbox;
mod collapse;
mod column;
mod container;
mod dialog;
mod divider;
mod drawer;
mod empty;
mod grid;
mod input;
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
mod row;
mod scroll;
mod select;
mod slider;
mod space;
mod statistic;
mod steps;
mod switch;
mod table;
mod tabs;
mod tag;
mod tag_input;
mod text;
mod tree;
mod tree_select;
pub(crate) mod util;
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
pub use dialog::{Dialog, DialogAction};
pub use divider::Divider;
pub use drawer::{Drawer, DrawerSide};
pub use empty::Empty;
pub use grid::Grid;
pub use input::Input;
pub use input_number::InputNumber;
pub use link::{Link, LinkAction};
pub use list::List;
pub use loading::Loading;
pub use menu_bar::{MenuBar, MenuBarAction};
pub use menu_item::{MenuItem, MenuItemAction};
pub use message::{Message, MessageAction, MessageHost, MessageTheme};
pub use pagination::Pagination;
pub use progress::Progress;
pub use radio_group::RadioGroup;
pub use row::Row;
pub use scroll::Scroll;
pub use select::Select;
pub use slider::Slider;
pub use space::Space;
pub use statistic::Statistic;
pub use steps::Steps;
pub use switch::Switch;
pub use table::{Table, TableColumn, TableRowData};
pub use tabs::{Tabs, TabsTheme};
pub use tag::Tag;
pub use tag_input::TagInput;
pub use text::Text;
pub use tree::{Tree, TreeAction, TreeNode};
pub use tree_select::TreeSelect;
#[cfg(feature = "markup")]
pub use util::CustomWidget;
pub use virtual_list::{VirtualList, VirtualListAction};

#[cfg(feature = "markup")]
pub(crate) use container::ContainerKind;
#[cfg(feature = "markup")]
pub(crate) use scroll::scroll_node;
