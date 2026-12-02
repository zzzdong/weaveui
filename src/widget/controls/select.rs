//! `select` 控件。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle,
    Length, NodeData, OverlaySpec, PointerEvents, RawCommand, Style, TextVerticalAnchor, UiEvent, UiEventKind,
    VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, OverlayHandle, StyleMsg, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
};

/// 选择器值句柄。
#[derive(Debug, Clone)]
pub struct Select {
    id: WidgetId,
    /// 触发器根节点。
    pub root: Element,
    label: Element,
    items: Vec<Arc<str>>,
    rows: Vec<Element>,
}

enum SelectMsg {
    Toggle,
    Open,
    Close,
    Select(usize),
    Width(f64),
}

pub(crate) struct SelectWidget {
    root: Element,
    label: Element,
    arrow: Element,
    holder: Element,
    items: Vec<Arc<str>>,
    rows: Vec<Element>,
    selected: Option<usize>,
    open: Option<OverlayHandle>,
    width: f64,
    hovered: Option<Element>,
}

impl Select {
    /// 在父节点下建一个选择器（`selected` 越界落到最后一项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], selected: Option<usize>) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let handle = cx.mount_control(parent, SelectWidget::new(items.clone(), selected));
        let root = handle.root;
        let children = cx.node(root).expect("选择器根节点存在").child_nodes();
        let rows = cx
            .node(children[2])
            .map(|holder| holder.child_nodes().to_vec())
            .unwrap_or_default();
        Self {
            id: handle.id,
            root,
            label: children[0],
            items,
            rows,
        }
    }

    /// 当前选中文案。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> Option<String> {
        cx.node(self.label).and_then(|node| match node.data() {
            NodeData::Text { content, .. } => Some(content.to_string()),
            _ => None,
        })
    }

    /// 当前选中的下标。
    #[must_use]
    pub fn selected(&self, cx: &Ctx<'_>) -> Option<usize> {
        let value = self.value(cx)?;
        self.items.iter().position(|item| **item == value)
    }

    /// 设置触发器宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.tell(self.id, SelectMsg::Width(width));
    }

    /// 链式设置触发器宽度。
    pub fn with_width(self, cx: &mut Ctx<'_>, width: f64) -> Self {
        self.set_width(cx, width);
        self
    }

    /// 点中的是触发器。
    #[must_use]
    pub fn is_trigger(&self, node: Element) -> bool {
        self.root == node
    }

    /// 点中的是第几项（选项行固定存在，浮层关闭时也可定位）。
    #[must_use]
    pub fn option_at(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|row| *row == node)
    }

    /// 选中项的行节点。
    #[must_use]
    pub fn option_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).copied()
    }

    /// 展开 / 收起。
    pub fn toggle(&self, cx: &mut Ctx<'_>) {
        cx.tell(self.id, SelectMsg::Toggle);
    }

    /// 展开。
    pub fn open(&self, cx: &mut Ctx<'_>) {
        cx.tell(self.id, SelectMsg::Open);
    }

    /// 收起。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        cx.tell(self.id, SelectMsg::Close);
    }

    /// 选中某一项：更新文案并收起。
    pub fn select(&self, cx: &mut Ctx<'_>, index: usize) {
        cx.tell(self.id, SelectMsg::Select(index));
    }
}

impl SelectWidget {
    fn new(items: Vec<Arc<str>>, selected: Option<usize>) -> Self {
        let selected = selected.filter(|index| *index < items.len());
        Self {
            root: Element::default(),
            label: Element::default(),
            arrow: Element::default(),
            holder: Element::default(),
            items,
            rows: Vec::new(),
            selected,
            open: None,
            width: 180.0,
            hovered: None,
        }
    }

    fn trigger_style(&self, cx: &Ctx<'_>) -> Style {
        let theme = cx.theme();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(self.width);
        layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::SpaceBetween;
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        layout.border = Edges::all(1.0);
        visual.cursor = Cursor::Pointer;
        visual.background = theme.bg(BgToken::SpecialComponent);
        visual.color = theme.text(TextToken::Primary);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        visual.border_color = if self.hovered == Some(self.root) {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        Style { layout, visual }
    }

    fn apply_trigger(&self, cx: &mut Ctx<'_>) {
        let parts = self.trigger_style(cx);
        cx.set_layout(self.root, parts.layout);
        cx.set_visual(self.root, parts.visual);
        let arrow_color = if self.open.is_some() {
            cx.theme().brand(Shade::Base)
        } else {
            cx.theme().text(TextToken::Secondary)
        };
        cx.edit_visual(self.arrow, |visual| {
            visual.color = arrow_color;
            visual.pointer_events = PointerEvents::None;
        });
    }

    fn apply_options(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        for (index, row) in self.rows.iter().enumerate() {
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(32.0);
            layout.padding = Edges::new(0.0, padding, 0.0, padding);
            visual.cursor = Cursor::Pointer;
            if self.selected == Some(index) {
                visual.background = theme.brand(Shade::Light);
                visual.color = theme.text(TextToken::Brand);
            } else {
                visual.color = theme.text(TextToken::Primary);
                if self.hovered == Some(*row) {
                    visual.background = theme.bg(BgToken::ContainerHover);
                }
            }
            cx.set_layout(*row, layout);
            cx.set_visual(*row, visual);
        }
    }

    fn open_menu(&mut self, cx: &mut Ctx<'_>) {
        if self.open.is_some() || self.items.is_empty() {
            return;
        }
        let theme = cx.theme_shared();
        let width = cx
            .bounds(self.root)
            .map(|rect| rect.width())
            .filter(|value| *value > 0.0)
            .unwrap_or(self.width);
        let handle = cx.open_overlay(
            OverlaySpec::anchored(self.root)
                .gap(4.0)
                .fit_content()
                .dismiss(DismissPolicy::All),
        );
        let mut panel = Style::default();
        panel.layout.direction = FlexDirection::Column;
        panel.layout.width = Length::px(width);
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
        self.apply_options(cx);
        self.apply_trigger(cx);
    }

    fn close_menu(&mut self, cx: &mut Ctx<'_>) {
        if let Some(handle) = self.open.take() {
            for row in &self.rows {
                cx.append(self.holder, *row);
            }
            cx.close_overlay(handle);
        }
        self.hovered = None;
        self.apply_trigger(cx);
    }

    fn select(&mut self, cx: &mut Ctx<'_>, index: usize) {
        let Some(item) = self.items.get(index).cloned() else {
            return;
        };
        self.selected = Some(index);
        cx.set_text(self.label, item);
        self.close_menu(cx);
    }
}

impl Widget for SelectWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: self
                    .selected
                    .map_or_else(|| Arc::from("请选择"), |index| Arc::clone(&self.items[index])),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let mut label_visual = VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        cx.set_layout(label, LayoutStyle::default());
        cx.set_visual(label, label_visual);

        let icon_size = theme.font(FontToken::BodyMedium).size;
        let arrow = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::ChevronDown,
                size: icon_size,
            },
        );
        let mut arrow_layout = LayoutStyle::default();
        arrow_layout.width = Length::px(icon_size);
        arrow_layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
        cx.set_layout(arrow, arrow_layout);
        cx.set_visual(arrow, VisualStyle::default());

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
        self.arrow = arrow;
        self.holder = holder;
        self.apply_trigger(cx);
        self.apply_options(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                if event.target == self.root {
                    Some(self.root)
                } else {
                    self.rows.iter().copied().find(|row| *row == event.target)
                }
            }
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_trigger(cx);
            self.apply_options(cx);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } if *key == self.root => {
                if self.open.is_some() {
                    self.close_menu(cx);
                } else {
                    self.open_menu(cx);
                }
                true
            }
            RawCommand::OverlayDismiss { key, .. } if self.open.is_some_and(|handle| handle.key == *key) => {
                self.close_menu(cx);
                true
            }
            // 选项点击留给宿主：宿主读 `option_at(key)` 后调用 `select`。
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_trigger(cx);
        self.apply_options(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<SelectMsg>() else {
            return false;
        };
        match msg {
            SelectMsg::Toggle => {
                if self.open.is_some() {
                    self.close_menu(cx);
                } else {
                    self.open_menu(cx);
                }
            }
            SelectMsg::Open => self.open_menu(cx),
            SelectMsg::Close => self.close_menu(cx),
            SelectMsg::Select(index) => self.select(cx, *index),
            SelectMsg::Width(width) => {
                self.width = *width;
                self.apply_trigger(cx);
            }
        }
        true
    }
}
