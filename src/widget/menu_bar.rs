//! `menu_bar` 控件：横排菜单标题 + 各自的下拉浮层，互斥开合。

use super::ctx::Ctx;
use super::theme::{BgToken, BorderToken, ControlHeight, PaddingLr, RadiusToken, SizeToken, TextToken};
use crate::dom::{Element, EventFlow, LayoutStyle, Length, NodeData, RawCommand, Style, UiEvent, VisualStyle};
use crate::geom::{Corners, Edges, Size};

use super::menu_item::{MenuItem, MenuItemAction};

/// 菜单栏向宿主报告的语义结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuBarAction {
    /// 与本控件无关。
    Ignored,
    /// 开合 / 关闭已由菜单栏处理（含打开一个时关掉另一个）。
    Handled,
    /// 选中了第 `menu` 个标题下的第 `item` 项。
    Selected { menu: usize, item: usize },
}

/// 菜单栏：自身占满父容器宽度，标题按内容宽度靠左聚合。
pub struct MenuBar {
    /// 菜单栏根节点。
    pub root: Element,
    menus: Vec<MenuItem>,
}

impl MenuBar {
    /// 在父节点下建一个菜单栏；`height` 是整条的高度，标题按主题取较小高度。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, height: f64, entries: &[(&str, &[&str])]) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut bar_layout = LayoutStyle::default();
        let mut bar_visual = VisualStyle::default();
        bar_layout.direction = crate::dom::FlexDirection::Row;
        bar_layout.align_items = crate::dom::AlignItems::Center;
        bar_layout.height = Length::px(height);
        bar_layout.padding = Edges::symmetric(0.0, theme.px(SizeToken::PaddingLr(PaddingLr::S)));
        bar_layout.gap = Size::new(2.0, 0.0);
        bar_layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
        bar_visual.background = theme.bg(BgToken::Container);
        bar_visual.border_color = theme.border(BorderToken::Level2);
        cx.set_layout(root, bar_layout);
        cx.set_visual(root, bar_visual.clone());

        let title_height = theme.px(SizeToken::Comp(ControlHeight::S)).min(height - 4.0);
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let text_color = theme.text(TextToken::Primary);
        let hover = theme.bg(BgToken::ContainerHover);
        let radius = theme.radius(RadiusToken::Default);
        let mut menus = Vec::with_capacity(entries.len());
        for (label, items) in entries {
            let mut menu = MenuItem::build(cx, root, *label, items);
            let mut trigger = Style::default();
            trigger.layout.direction = crate::dom::FlexDirection::Row;
            trigger.layout.align_items = crate::dom::AlignItems::Center;
            trigger.layout.height = Length::px(title_height);
            trigger.layout.padding = Edges::new(0.0, padding, 0.0, padding);
            trigger.visual.corner_radius = Corners::all(radius);
            trigger.visual.color = text_color;
            menu.set_trigger_style(cx, trigger, Some(hover));
            menus.push(menu);
        }
        Self { root, menus }
    }

    /// 第 `index` 个标题的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn title_root(&self, index: usize) -> Option<Element> {
        self.menus.get(index).map(|menu| menu.root)
    }

    /// 第 `menu` 个标题下第 `item` 项的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn item_root(&self, menu: usize, item: usize) -> Option<Element> {
        self.menus.get(menu)?.item_root(item)
    }

    /// 当前展开的标题下标。
    #[must_use]
    pub fn open_menu(&self) -> Option<usize> {
        self.menus.iter().position(MenuItem::is_open)
    }

    /// 收起全部下拉。
    pub fn close(&mut self, cx: &mut Ctx<'_>) {
        for menu in &mut self.menus {
            menu.close(cx);
        }
    }

    /// 处理节点级事件（标题悬停与菜单项悬停）。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        for menu in &mut self.menus {
            if menu.on_event(event, cx) == EventFlow::Handled {
                return EventFlow::Handled;
            }
        }
        EventFlow::Pass
    }

    /// 认领命令：一个标题打开时先关掉其它标题的下拉。
    pub fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> MenuBarAction {
        for (index, menu) in self.menus.iter_mut().enumerate() {
            match menu.on_command(command, cx) {
                MenuItemAction::Selected(item) => {
                    self.close_others(index, cx);
                    return MenuBarAction::Selected { menu: index, item };
                }
                MenuItemAction::Toggled | MenuItemAction::Dismissed => {
                    if menu.is_open() {
                        self.close_others(index, cx);
                    }
                    return MenuBarAction::Handled;
                }
                MenuItemAction::Ignored => {}
            }
        }
        MenuBarAction::Ignored
    }

    /// 从当前主题重建标题与已展开菜单项的样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        for menu in &mut self.menus {
            menu.sync(cx);
        }
    }

    fn close_others(&mut self, keep: usize, cx: &mut Ctx<'_>) {
        for (index, menu) in self.menus.iter_mut().enumerate() {
            if index != keep {
                menu.close(cx);
            }
        }
    }
}
