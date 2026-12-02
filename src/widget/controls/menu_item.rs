//! `menu_item` 控件：一个菜单标题及其下拉浮层。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData,
    OverlaySpec, RawCommand, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Color, Corners, Edges};
use crate::widget::ctx::{Ctx, OverlayHandle, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, PaddingLr, RadiusToken, SizeToken, TextToken};

/// 菜单向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItemAction {
    /// 触发器打开。
    Toggled,
    /// 选中某一项。
    Selected(usize),
}

/// 菜单值句柄。
#[derive(Debug, Clone)]
pub struct MenuItem {
    pub(crate) id: WidgetId,
    /// 触发器根节点。
    pub root: Element,
    rows: Vec<Element>,
}

enum MenuItemMsg {
    TriggerStyle(Box<Style>, Option<Color>),
    Label(Arc<str>),
    Toggle,
    OpenAt(f64, f64),
    Close,
}

pub(crate) struct MenuItemWidget {
    root: Element,
    label: Element,
    label_text: Arc<str>,
    holder: Element,
    items: Vec<Arc<str>>,
    rows: Vec<Element>,
    base_style: Style,
    hover_color: Option<Color>,
    trigger_hovered: bool,
    open: Option<OverlayHandle>,
    hovered: Option<Element>,
    width: f64,
}

impl MenuItem {
    /// 在父节点下建一个菜单。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: impl Into<Arc<str>>, items: &[&str]) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let handle = cx.mount_control(parent, MenuItemWidget::new(label.into(), items.clone()));
        let root = handle.root;
        let children = cx.node(root).expect("菜单根节点存在").child_nodes();
        let rows = cx
            .node(children[1])
            .map(|holder| holder.child_nodes().to_vec())
            .unwrap_or_default();
        Self {
            id: handle.id,
            root,
            rows,
        }
    }

    /// 改触发器基础样式与悬停底色。
    pub fn set_trigger_style(&self, cx: &mut Ctx<'_>, base: Style, hover: Option<Color>) {
        cx.tell(self.id, MenuItemMsg::TriggerStyle(Box::new(base), hover));
    }

    /// 改触发器文案。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.id, MenuItemMsg::Label(text.into()));
    }

    /// 实例句柄（宿主区分动作来源用）。
    #[must_use]
    pub const fn handle(&self) -> crate::widget::ctx::WidgetHandle {
        crate::widget::ctx::WidgetHandle {
            id: self.id,
            root: self.root,
        }
    }

    /// 点中的是触发器。
    #[must_use]
    pub fn is_trigger(&self, node: Element) -> bool {
        self.root == node
    }

    /// 点中的是第几项（行固定存在，关闭时也可定位）。
    #[must_use]
    pub fn item_at(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|row| *row == node)
    }

    /// 某一项的根节点。
    #[must_use]
    pub fn item_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).copied()
    }

    /// 开合菜单。
    pub fn toggle(&self, cx: &mut Ctx<'_>) {
        cx.tell(self.id, MenuItemMsg::Toggle);
    }

    /// 在窗口逻辑坐标打开（右键菜单）。
    pub fn open_at(&self, cx: &mut Ctx<'_>, x: f64, y: f64) {
        cx.tell(self.id, MenuItemMsg::OpenAt(x, y));
    }

    /// 收起菜单。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        cx.tell(self.id, MenuItemMsg::Close);
    }
}

impl MenuItemWidget {
    fn new(label: Arc<str>, items: Vec<Arc<str>>) -> Self {
        let mut base_layout = LayoutStyle::default();
        let mut base_visual = VisualStyle::default();
        base_layout.direction = FlexDirection::Row;
        base_layout.align_items = AlignItems::Center;
        base_layout.height = Length::px(28.0);
        base_layout.padding = Edges::new(0.0, 8.0, 0.0, 0.0);
        base_visual.cursor = Cursor::Pointer;
        base_visual.corner_radius = Corners::all(4.0);
        Self {
            root: Element::default(),
            label: Element::default(),
            label_text: label,
            holder: Element::default(),
            items,
            rows: Vec::new(),
            base_style: Style {
                layout: base_layout,
                visual: base_visual,
            },
            hover_color: None,
            trigger_hovered: false,
            open: None,
            hovered: None,
            width: 160.0,
        }
    }

    fn apply_trigger(&self, cx: &mut Ctx<'_>) {
        let mut style = self.base_style.clone();
        if self.trigger_hovered || self.open.is_some() {
            style.visual.background = self
                .hover_color
                .unwrap_or_else(|| cx.theme().bg(BgToken::ContainerHover));
        }
        cx.set_layout(self.root, style.layout);
        cx.set_visual(self.root, style.visual);
    }

    fn close(&mut self, cx: &mut Ctx<'_>) {
        if let Some(handle) = self.open.take() {
            for row in &self.rows {
                cx.append(self.holder, *row);
            }
            cx.close_overlay(handle);
        }
        self.hovered = None;
        self.apply_trigger(cx);
    }

    fn open(&mut self, cx: &mut Ctx<'_>, spec: OverlaySpec) {
        if self.open.is_some() || self.items.is_empty() {
            return;
        }
        let theme = cx.theme_shared();
        let handle = cx.open_overlay(spec.gap(4.0).fit_content().dismiss(DismissPolicy::All));
        let mut panel = Style::default();
        panel.layout.direction = FlexDirection::Column;
        panel.layout.width = Length::px(self.width);
        panel.layout.padding = Edges::all(4.0);
        panel.layout.border = Edges::all(1.0);
        panel.visual.background = theme.bg(BgToken::Container);
        panel.visual.border_color = theme.border(BorderToken::Level1);
        panel.visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        cx.set_layout(handle.root, panel.layout);
        cx.set_visual(handle.root, panel.visual);
        for row in &self.rows {
            cx.append(handle.root, *row);
        }
        self.open = Some(handle);
        self.apply_rows(cx);
        self.apply_trigger(cx);
    }

    fn row_style(theme: &crate::widget::theme::UiTheme, padding: f64, hovered: bool) -> Style {
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.height = Length::px(32.0);
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        visual.cursor = Cursor::Pointer;
        visual.color = theme.text(TextToken::Primary);
        if hovered {
            visual.background = theme.bg(BgToken::ContainerHover);
        }
        Style { layout, visual }
    }

    fn apply_rows(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        for row in &self.rows {
            let parts = Self::row_style(&theme, padding, self.hovered == Some(*row));
            cx.set_layout(*row, parts.layout);
            cx.set_visual(*row, parts.visual);
        }
    }

    fn row_index(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|row| *row == node)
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
        let mut label_visual = VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        cx.set_layout(label, LayoutStyle::default());
        cx.set_visual(label, label_visual);
        let holder = cx.create_child(root, NodeData::Div);
        let mut hidden = LayoutStyle::default();
        hidden.display = Display::None;
        cx.set_layout(holder, hidden);
        for item in &self.items {
            let row = cx.create_child(holder, NodeData::Div);
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let mut text_visual = VisualStyle::default();
            text_visual.inherit_color = true;
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(text, LayoutStyle::default());
            cx.set_visual(text, text_visual);
            self.rows.push(row);
        }
        self.root = root;
        self.label = label;
        self.holder = holder;
        self.apply_trigger(cx);
        self.apply_rows(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target == self.root {
            let hovered = match &event.kind {
                UiEventKind::PointerEnter { .. } => true,
                UiEventKind::PointerLeave { .. } => false,
                _ => return EventFlow::Pass,
            };
            if hovered != self.trigger_hovered {
                self.trigger_hovered = hovered;
                self.apply_trigger(cx);
            }
            return EventFlow::Pass;
        }
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.rows.iter().copied().find(|row| *row == event.target),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_rows(cx);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } if *key == self.root => {
                if self.open.is_some() {
                    self.close(cx);
                } else {
                    self.open(cx, OverlaySpec::anchored(self.root));
                    cx.notify_parent(MenuItemAction::Toggled);
                }
                true
            }
            RawCommand::Click { key: Some(key), .. } => {
                let Some(index) = self.row_index(*key) else {
                    return false;
                };
                self.close(cx);
                cx.notify_parent(MenuItemAction::Selected(index));
                true
            }
            RawCommand::OverlayDismiss { key, .. } if self.open.is_some_and(|handle| handle.key == *key) => {
                self.close(cx);
                true
            }
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_trigger(cx);
        self.apply_rows(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<MenuItemMsg>() else {
            return false;
        };
        match msg {
            MenuItemMsg::TriggerStyle(base, hover) => {
                self.base_style = (**base).clone();
                self.hover_color = *hover;
                self.apply_trigger(cx);
            }
            MenuItemMsg::Label(text) => {
                self.label_text = Arc::clone(text);
                cx.set_text(self.label, Arc::clone(text));
            }
            MenuItemMsg::Toggle => {
                if self.open.is_some() {
                    self.close(cx);
                } else {
                    self.open(cx, OverlaySpec::anchored(self.root));
                    cx.notify_parent(MenuItemAction::Toggled);
                }
            }
            MenuItemMsg::OpenAt(x, y) => self.open(cx, OverlaySpec::at(*x, *y)),
            MenuItemMsg::Close => self.close(cx),
        }
        true
    }
}
