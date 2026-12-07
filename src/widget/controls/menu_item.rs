//! `menu_item` 控件：一个菜单标题及其下拉浮层。
//!
//! 浮层归菜单实例：句柄用 `Ctx::open_overlay_for` 代开，`OverlayDismiss` 仍回投给实例。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, EventFlow, FlexDirection, Length, NodeData, OverlaySpec,
    RawCommand, Style, TextVerticalAnchor, UiEvent, UiEventKind,
};
use crate::geom::{Color, Corners, Edges};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget, WidgetHandle};
use crate::widget::theme::{BgToken, BorderToken, FontToken, PaddingLr, RadiusToken, SizeToken, TextToken, UiTheme};

/// 菜单向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItemAction {
    /// 触发器打开。
    Toggled,
    /// 选中某一项。
    Selected(usize),
}

/// 菜单状态：浮层、触发器样式、悬停项与禁用项。
#[derive(Debug, Clone)]
pub(crate) struct MenuState {
    open: Option<OverlayHandle>,
    trigger_hovered: bool,
    hovered: Option<Element>,
    disabled: Vec<bool>,
    base: Style,
    hover: Option<Color>,
}

impl Default for MenuState {
    fn default() -> Self {
        let mut base_layout = crate::dom::LayoutStyle::default();
        let mut base_visual = crate::dom::VisualStyle::default();
        base_layout.direction = FlexDirection::Row;
        base_layout.align_items = AlignItems::Center;
        base_layout.height = Length::px(28.0);
        base_layout.padding = Edges::new(0.0, 8.0, 0.0, 0.0);
        base_visual.cursor = Cursor::Pointer;
        base_visual.corner_radius = Corners::all(4.0);
        Self {
            open: None,
            trigger_hovered: false,
            hovered: None,
            disabled: Vec::new(),
            base: Style {
                layout: base_layout,
                visual: base_visual,
            },
            hover: None,
        }
    }
}

/// 菜单的节点零件。
#[derive(Debug, Clone)]
pub(crate) struct MenuParts {
    root: Element,
    label: Element,
    holder: Element,
    rows: Vec<Element>,
    width: f64,
}

/// 菜单值句柄。
#[derive(Debug, Clone)]
pub struct MenuItem {
    /// 触发器根节点。
    pub root: Element,
    parts: MenuParts,
    state: Rc<RefCell<MenuState>>,
}

pub(crate) struct MenuItemWidget {
    root: Element,
    label_text: Arc<str>,
    items: Vec<Arc<str>>,
    parts: MenuParts,
    state: Rc<RefCell<MenuState>>,
}

impl MenuItem {
    /// 在父节点下建一个菜单。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: impl Into<Arc<str>>, items: &[&str]) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let state = Rc::new(RefCell::new(MenuState::default()));
        let handle = cx.mount_control(parent, MenuItemWidget::new(label.into(), items, Rc::clone(&state)));
        let root = handle.root;
        let (label_node, holder) = {
            let children = cx.node(root).expect("菜单根节点存在").child_nodes();
            (children[0], children[1])
        };
        let rows = cx
            .node(holder)
            .map(|node| node.child_nodes().to_vec())
            .unwrap_or_default();
        let parts = MenuParts {
            root,
            label: label_node,
            holder,
            rows,
            width: 160.0,
        };
        Self { root, parts, state }
    }

    /// 建一个程序化上下文菜单：没有可见触发器，也不进布局。
    ///
    /// DOM 上只留一个 [`Display::None`](Display::None) 的隐藏根（挂窗口根下，随
    /// 归属实例卸载级联消失）；菜单行平时收在隐藏 holder，[`MenuItem::open_at`]
    /// 时搬进浮层。选中动作照常经 `on_child_action(MenuItemAction::Selected)`
    /// 上报给挂载它的实例——宿主不必再为右键菜单伪造 0×0 隐藏触发器。
    pub fn build_context(cx: &mut Ctx<'_>, items: &[&str]) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let state = Rc::new(RefCell::new(MenuState::default()));
        let handle = cx.mount_hidden(MenuItemWidget::new("".into(), items, Rc::clone(&state)));
        let root = handle.root;
        let (label, holder) = {
            let children = cx.node(root).expect("菜单根节点存在").child_nodes();
            (children[0], children[1])
        };
        let rows = cx
            .node(holder)
            .map(|node| node.child_nodes().to_vec())
            .unwrap_or_default();
        let parts = MenuParts {
            root,
            label,
            holder,
            rows,
            width: 160.0,
        };
        Self { root, parts, state }
    }

    /// 改触发器基础样式与悬停底色。
    pub fn set_trigger_style(&self, cx: &mut Ctx<'_>, base: Style, hover: Option<Color>) {
        let state = {
            let mut state = self.state.borrow_mut();
            state.base = base;
            state.hover = hover;
            state.clone()
        };
        MenuParts::render_trigger(cx, self.parts.root, &state);
    }

    /// 改触发器文案。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.parts.label, text);
    }

    /// 启用 / 禁用某一项：禁用项不着色、不响应悬停与点击。
    pub fn set_item_enabled(&self, cx: &mut Ctx<'_>, index: usize, enabled: bool) {
        let state = {
            let mut state = self.state.borrow_mut();
            if state.disabled.len() <= index {
                state.disabled.resize(index + 1, false);
            }
            let disabled = !enabled;
            if state.disabled[index] == disabled {
                return;
            }
            state.disabled[index] = disabled;
            state.clone()
        };
        MenuParts::render_rows(cx, &self.parts.rows, &state);
    }

    /// 实例句柄（宿主区分动作来源用）。
    #[must_use]
    pub fn handle(&self, cx: &Ctx<'_>) -> WidgetHandle {
        cx.handle_of(self.root)
    }

    /// 点中的是触发器。
    #[must_use]
    pub fn is_trigger(&self, node: Element) -> bool {
        self.parts.root == node
    }

    /// 点中的是第几项（行固定存在，关闭时也可定位）。
    #[must_use]
    pub fn item_at(&self, node: Element) -> Option<usize> {
        self.parts.rows.iter().position(|row| *row == node)
    }

    /// 某一项的根节点。
    #[must_use]
    pub fn item_root(&self, index: usize) -> Option<Element> {
        self.parts.rows.get(index).copied()
    }

    /// 开合菜单。
    pub fn toggle(&self, cx: &mut Ctx<'_>) {
        if self.state.borrow().open.is_some() {
            self.parts.close(cx, &self.state);
        } else {
            let owner = cx.handle_of(self.root).id;
            self.parts
                .open(cx, owner, OverlaySpec::anchored(self.root), &self.state);
        }
    }

    /// 在窗口逻辑坐标打开（右键菜单）。
    pub fn open_at(&self, cx: &mut Ctx<'_>, x: f64, y: f64) {
        let owner = cx.handle_of(self.root).id;
        self.parts.open(cx, owner, OverlaySpec::at(x, y), &self.state);
    }

    /// 收起菜单。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        self.parts.close(cx, &self.state);
    }
}

impl MenuParts {
    fn render_trigger(cx: &mut Ctx<'_>, root: Element, state: &MenuState) {
        let mut style = state.base.clone();
        if state.trigger_hovered || state.open.is_some() {
            let hover = state.hover.unwrap_or_else(|| cx.theme().bg(BgToken::ContainerHover));
            style.visual.background = hover;
        }
        cx.edit_layout(root, |layout| *layout = style.layout);
        cx.edit_visual(root, |visual| *visual = style.visual);
    }

    fn render_rows(cx: &mut Ctx<'_>, rows: &[Element], state: &MenuState) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        for (index, row) in rows.iter().enumerate() {
            let disabled = state.disabled.get(index).copied().unwrap_or(false);
            let hovered = state.hovered == Some(*row) && !disabled;
            let parts = row_style(&theme, padding, hovered, disabled);
            cx.edit_layout(*row, |layout| *layout = parts.layout);
            cx.edit_visual(*row, |visual| *visual = parts.visual);
        }
    }

    fn open(&self, cx: &mut Ctx<'_>, owner: crate::dom::WidgetId, spec: OverlaySpec, state: &Rc<RefCell<MenuState>>) {
        if state.borrow().open.is_some() || self.rows.is_empty() {
            return;
        }
        let theme = cx.theme_shared();
        let handle = cx.open_overlay_for(owner, spec.gap(4.0).fit_content().dismiss(DismissPolicy::All));
        let background = theme.bg(BgToken::Container);
        let border = theme.border(BorderToken::Level1);
        let radius = theme.radius(RadiusToken::Default);
        cx.edit_layout(handle.root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.width = Length::px(self.width);
            layout.padding = Edges::all(4.0);
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(handle.root, |visual| {
            visual.background = background;
            visual.border_color = border;
            visual.corner_radius = Corners::all(radius);
        });
        for row in &self.rows {
            cx.append(handle.root, *row);
        }
        let value = {
            let mut value = state.borrow_mut();
            value.open = Some(handle);
            value.clone()
        };
        Self::render_rows(cx, &self.rows, &value);
        Self::render_trigger(cx, self.root, &value);
    }

    fn close(&self, cx: &mut Ctx<'_>, state: &Rc<RefCell<MenuState>>) {
        let handle = state.borrow_mut().open.take();
        if let Some(handle) = handle {
            for row in &self.rows {
                cx.append(self.holder, *row);
            }
            cx.close_overlay(handle);
        }
        let value = {
            let mut value = state.borrow_mut();
            value.hovered = None;
            value.clone()
        };
        Self::render_trigger(cx, self.root, &value);
    }

    fn index_of(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|row| *row == node)
    }
}

fn row_style(theme: &UiTheme, padding: f64, hovered: bool, disabled: bool) -> Style {
    let mut layout = crate::dom::LayoutStyle::default();
    let mut visual = crate::dom::VisualStyle::default();
    layout.direction = FlexDirection::Row;
    layout.align_items = AlignItems::Center;
    layout.height = Length::px(32.0);
    layout.padding = Edges::new(0.0, padding, 0.0, padding);
    visual.cursor = if disabled { Cursor::Default } else { Cursor::Pointer };
    visual.color = theme.text(if disabled {
        TextToken::Disabled
    } else {
        TextToken::Primary
    });
    if hovered {
        visual.background = theme.bg(BgToken::ContainerHover);
    }
    Style { layout, visual }
}

impl MenuItemWidget {
    fn new(label: Arc<str>, items: Vec<Arc<str>>, state: Rc<RefCell<MenuState>>) -> Self {
        state.borrow_mut().disabled = vec![false; items.len()];
        Self {
            root: Element::default(),
            label_text: label,
            items,
            parts: MenuParts {
                root: Element::default(),
                label: Element::default(),
                holder: Element::default(),
                rows: Vec::new(),
                width: 160.0,
            },
            state,
        }
    }
}

impl Widget for MenuItemWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.label_text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let mut label_visual = crate::dom::VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        cx.set_layout(label, crate::dom::LayoutStyle::default());
        cx.set_visual(label, label_visual);
        let holder = cx.create_child(root, NodeData::Div);
        cx.edit_layout(holder, |layout| layout.display = Display::None);
        let mut rows = Vec::new();
        for item in &self.items {
            let row = cx.create_child(holder, NodeData::Div);
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let mut text_visual = crate::dom::VisualStyle::default();
            text_visual.inherit_color = true;
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(text, crate::dom::LayoutStyle::default());
            cx.set_visual(text, text_visual);
            rows.push(row);
        }
        self.root = root;
        self.parts = MenuParts {
            root,
            label,
            holder,
            rows,
            width: 160.0,
        };
        let state = self.state.borrow().clone();
        MenuParts::render_trigger(cx, root, &state);
        MenuParts::render_rows(cx, &self.parts.rows, &state);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target == self.parts.root {
            let hovered = match &event.kind {
                UiEventKind::PointerEnter { .. } => true,
                UiEventKind::PointerLeave { .. } => false,
                _ => return EventFlow::Pass,
            };
            let state = {
                let mut state = self.state.borrow_mut();
                if hovered == state.trigger_hovered {
                    return EventFlow::Pass;
                }
                state.trigger_hovered = hovered;
                state.clone()
            };
            MenuParts::render_trigger(cx, self.parts.root, &state);
            return EventFlow::Pass;
        }
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.parts.rows.iter().copied().find(|row| *row == event.target),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let state = {
            let mut state = self.state.borrow_mut();
            if next == state.hovered {
                return EventFlow::Pass;
            }
            state.hovered = next;
            state.clone()
        };
        MenuParts::render_rows(cx, &self.parts.rows, &state);
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } if *key == self.parts.root => {
                if self.state.borrow().open.is_some() {
                    self.parts.close(cx, &self.state);
                } else {
                    self.parts
                        .open(cx, cx.widget_id(), OverlaySpec::anchored(self.parts.root), &self.state);
                    cx.notify_parent(MenuItemAction::Toggled);
                }
                true
            }
            RawCommand::Click { key: Some(key), .. } => {
                let Some(index) = self.parts.index_of(*key) else {
                    return false;
                };
                if self.state.borrow().disabled.get(index).copied().unwrap_or(false) {
                    return true;
                }
                self.parts.close(cx, &self.state);
                cx.notify_parent(MenuItemAction::Selected(index));
                true
            }
            RawCommand::OverlayDismiss { key, .. }
                if self.state.borrow().open.is_some_and(|handle| handle.key == *key) =>
            {
                self.parts.close(cx, &self.state);
                true
            }
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let state = self.state.borrow().clone();
        MenuParts::render_trigger(cx, self.parts.root, &state);
        MenuParts::render_rows(cx, &self.parts.rows, &state);
    }
}
