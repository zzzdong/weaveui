//! `menu_bar` 控件：横排菜单标题 + 各自的下拉浮层，互斥开合。

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::menu_item::{MenuItem, MenuItemAction};
use crate::dom::{AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, Style, VisualStyle, WidgetId};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, ControlHeight, PaddingLr, RadiusToken, SizeToken, TextToken};

/// 菜单栏向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuBarAction {
    /// 选中了第 `menu` 个标题下的第 `item` 项。
    Selected { menu: usize, item: usize },
}

/// 菜单栏值句柄。
#[derive(Debug, Clone)]
pub struct MenuBar {
    /// 菜单栏根节点。
    pub root: Element,
    menus: Rc<RefCell<Vec<MenuItem>>>,
}

pub(crate) struct MenuBarWidget {
    root: Element,
    height: f64,
    entries: Vec<(Arc<str>, Vec<Arc<str>>)>,
    menus: Rc<RefCell<Vec<MenuItem>>>,
}

impl MenuBar {
    /// 在父节点下建一个菜单栏；`height` 是整条高度。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, height: f64, entries: &[(&str, &[&str])]) -> Self {
        let entries: Vec<(Arc<str>, Vec<Arc<str>>)> = entries
            .iter()
            .map(|(label, items)| (Arc::from(*label), items.iter().map(|item| Arc::from(*item)).collect()))
            .collect();
        let menus = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.mount_control(parent, MenuBarWidget::new(height, entries, Rc::clone(&menus)));
        Self {
            root: handle.root,
            menus,
        }
    }

    /// 第 `index` 个标题的根节点。
    #[must_use]
    pub fn title_root(&self, index: usize) -> Option<Element> {
        self.menus.borrow().get(index).map(|menu| menu.root)
    }

    /// 第 `menu` 个标题下第 `item` 项的根节点。
    #[must_use]
    pub fn item_root(&self, menu: usize, item: usize) -> Option<Element> {
        self.menus.borrow().get(menu)?.item_root(item)
    }

    /// 收起全部下拉。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        for menu in self.menus.borrow().iter() {
            menu.close(cx);
        }
    }
}

impl MenuBarWidget {
    fn new(height: f64, entries: Vec<(Arc<str>, Vec<Arc<str>>)>, menus: Rc<RefCell<Vec<MenuItem>>>) -> Self {
        Self {
            root: Element::default(),
            height,
            entries,
            menus,
        }
    }

    fn close_others(&self, keep: usize, cx: &mut Ctx<'_>) {
        for (index, menu) in self.menus.borrow().iter().enumerate() {
            if index != keep {
                menu.close(cx);
            }
        }
    }
}

impl Widget for MenuBarWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let mut bar_layout = LayoutStyle::default();
        let mut bar_visual = VisualStyle::default();
        bar_layout.direction = FlexDirection::Row;
        bar_layout.align_items = AlignItems::Center;
        bar_layout.height = Length::px(self.height);
        bar_layout.padding = Edges::symmetric(0.0, theme.px(SizeToken::PaddingLr(PaddingLr::S)));
        bar_layout.gap = Size::new(2.0, 0.0);
        bar_layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
        bar_visual.background = theme.bg(BgToken::Container);
        bar_visual.border_color = theme.border(BorderToken::Level2);
        cx.set_layout(root, bar_layout);
        cx.set_visual(root, bar_visual);

        let title_height = theme.px(SizeToken::Comp(ControlHeight::S)).min(self.height - 4.0);
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let text_color = theme.text(TextToken::Primary);
        let hover = theme.bg(BgToken::ContainerHover);
        let radius = theme.radius(RadiusToken::Default);
        for (label, items) in &self.entries {
            let item_refs: Vec<&str> = items.iter().map(|item| &**item).collect();
            let menu = MenuItem::build(cx, root, Arc::clone(label), &item_refs);
            let mut trigger = Style::default();
            trigger.layout.direction = FlexDirection::Row;
            trigger.layout.align_items = AlignItems::Center;
            trigger.layout.height = Length::px(title_height);
            trigger.layout.padding = Edges::new(0.0, padding, 0.0, padding);
            trigger.visual.corner_radius = Corners::all(radius);
            trigger.visual.color = text_color;
            menu.set_trigger_style(cx, trigger, Some(hover));
            self.menus.borrow_mut().push(menu);
        }
        self.root = root;
        root
    }

    fn on_child_action(&mut self, from: WidgetId, action: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        let Some(action) = action.downcast_ref::<MenuItemAction>() else {
            return false;
        };
        let index = self.menus.borrow().iter().position(|menu| menu.id == from);
        let Some(index) = index else {
            return false;
        };
        match action {
            MenuItemAction::Toggled => {
                self.close_others(index, cx);
                true
            }
            MenuItemAction::Selected(item) => {
                self.close_others(index, cx);
                cx.notify_parent(MenuBarAction::Selected {
                    menu: index,
                    item: *item,
                });
                true
            }
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let _ = cx;
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        let Some(style) = msg.downcast_ref::<StyleMsg>() else {
            return false;
        };
        cx.set_layout(self.root, style.layout);
        cx.set_visual(self.root, style.visual.clone());
        true
    }
}
