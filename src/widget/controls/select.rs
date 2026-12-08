//! `select` 控件。
//!
//! 浮层归属控件实例：句柄通过 `Ctx::open_overlay_for` 代实例开层，
//! `OverlayDismiss` 仍回投给实例，卸载控件时浮层随之关闭。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle,
    Length, NodeData, OverlaySpec, PointerEvents, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
    WidgetId,
};
use crate::geom::{Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, ShadowToken, SizeToken, TextToken,
};

/// 选择器值句柄。
#[derive(Debug, Clone)]
pub struct Select {
    /// 触发器根节点。
    pub root: Element,
    parts: SelectParts,
    items: Vec<Arc<str>>,
    state: Rc<Cell<SelectState>>,
}

super::util::impl_widget_handle!(Select);

/// 选择器状态：选中项、展开的浮层、悬停项。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct SelectState {
    selected: Option<usize>,
    open: Option<OverlayHandle>,
    hovered: Option<Element>,
}

/// 触发器的内部零件：文案、箭头、隐藏 holder 与选项行。
#[derive(Debug, Clone)]
pub(crate) struct SelectParts {
    root: Element,
    label: Element,
    arrow: Element,
    holder: Element,
    rows: Vec<Element>,
}

pub(crate) struct SelectWidget {
    root: Element,
    parts: SelectParts,
    items: Vec<Arc<str>>,
    state: Rc<Cell<SelectState>>,
}

impl Select {
    /// 从 XML 属性创建选择器。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let labels = item_list(attrs);
        let labels_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let selected = crate::widget::controls::util::attr(attrs, "selected").and_then(|v| v.parse::<usize>().ok());
        Self::build(cx, parent, &labels_refs, selected)
    }

    /// 在父节点下建一个选择器（`selected` 越界落到最后一项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], selected: Option<usize>) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let selected = selected.filter(|index| *index < items.len());
        let state = Rc::new(Cell::new(SelectState {
            selected,
            open: None,
            hovered: None,
        }));
        let handle = cx.mount_control(parent, SelectWidget::new(items.clone(), Rc::clone(&state)));
        let root = handle.root;
        let (label, arrow, holder) = {
            let children = cx.node(root).expect("选择器根节点存在").child_nodes();
            (children[0], children[1], children[2])
        };
        let rows = cx
            .node(holder)
            .map(|node| node.child_nodes().to_vec())
            .unwrap_or_default();
        let parts = SelectParts {
            root,
            label,
            arrow,
            holder,
            rows,
        };
        if let Some(index) = selected {
            cx.set_text(label, Arc::clone(&items[index]));
        }
        Self {
            root,
            parts,
            items,
            state,
        }
    }

    /// 当前选中文案。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> Option<String> {
        cx.node(self.parts.label).and_then(|node| match node.data() {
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

    /// 设置触发器宽度（只写宽度，主题同步不会覆盖）。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.parts.root, |layout| layout.width = Length::px(width));
    }

    /// 链式设置触发器宽度。
    pub fn with_width(self, cx: &mut Ctx<'_>, width: f64) -> Self {
        self.set_width(cx, width);
        self
    }

    /// 点中的是触发器。
    #[must_use]
    pub fn is_trigger(&self, node: Element) -> bool {
        self.parts.root == node
    }

    /// 点中的是第几项（选项行固定存在，浮层关闭时也可定位）。
    #[must_use]
    pub fn option_at(&self, node: Element) -> Option<usize> {
        self.parts.rows.iter().position(|row| *row == node)
    }

    /// 选中项的行节点。
    #[must_use]
    pub fn option_root(&self, index: usize) -> Option<Element> {
        self.parts.rows.get(index).copied()
    }

    /// 展开 / 收起：浮层归本控件实例，dismiss 仍回投给它。
    pub fn toggle(&self, cx: &mut Ctx<'_>) {
        if self.state.get().open.is_some() {
            self.parts.close(cx, &self.state);
        } else {
            let owner = cx.handle_of(self.root).id;
            self.parts.open(cx, owner, &self.state);
        }
    }

    /// 展开。
    pub fn open(&self, cx: &mut Ctx<'_>) {
        let owner = cx.handle_of(self.root).id;
        self.parts.open(cx, owner, &self.state);
    }

    /// 收起。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        self.parts.close(cx, &self.state);
    }

    /// 选中某一项：更新文案并收起。
    pub fn select(&self, cx: &mut Ctx<'_>, index: usize) {
        self.parts.select(cx, &self.items, index, &self.state);
    }
}

impl SelectParts {
    fn render_trigger(&self, cx: &mut Ctx<'_>, state: SelectState) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let height = theme.px(SizeToken::Comp(ControlHeight::M));
        let radius = theme.radius(RadiusToken::Default);
        cx.edit_layout(self.root, |layout| {
            layout.height = Length::px(height);
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::SpaceBetween;
            layout.padding = Edges::new(0.0, padding, 0.0, padding);
            layout.border = Edges::all(1.0);
        });
        let border = if state.hovered == Some(self.root) {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        let background = theme.bg(BgToken::SpecialComponent);
        let color = theme.text(TextToken::Primary);
        cx.edit_visual(self.root, |visual| {
            visual.cursor = Cursor::Pointer;
            visual.background = background;
            visual.color = color;
            visual.corner_radius = Corners::all(radius);
            visual.border_color = border;
        });
        let arrow_color = if state.open.is_some() {
            theme.brand(Shade::Base)
        } else {
            theme.text(TextToken::Secondary)
        };
        cx.edit_visual(self.arrow, |visual| {
            visual.color = arrow_color;
            visual.pointer_events = PointerEvents::None;
        });
    }

    fn render_options(&self, cx: &mut Ctx<'_>, state: SelectState) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let selected_bg = theme.brand(Shade::Light);
        let hover_bg = theme.bg(BgToken::ContainerHover);
        let brand = theme.text(TextToken::Brand);
        let primary = theme.text(TextToken::Primary);
        for (index, row) in self.rows.iter().enumerate() {
            let active = state.selected == Some(index);
            let hovered = state.hovered == Some(*row);
            cx.edit_layout(*row, |layout| {
                layout.direction = FlexDirection::Row;
                layout.align_items = AlignItems::Center;
                layout.height = Length::px(32.0);
                layout.padding = Edges::new(0.0, padding, 0.0, padding);
            });
            cx.edit_visual(*row, |visual| {
                visual.cursor = Cursor::Pointer;
                visual.background = if active {
                    selected_bg
                } else if hovered {
                    hover_bg
                } else {
                    crate::geom::Color::TRANSPARENT
                };
                visual.color = if active { brand } else { primary };
            });
        }
    }

    fn open(&self, cx: &mut Ctx<'_>, owner: WidgetId, state: &Rc<Cell<SelectState>>) {
        let mut value = state.get();
        if value.open.is_some() || self.rows.is_empty() {
            return;
        }
        let theme = cx.theme_shared();
        let width = cx
            .bounds(self.root)
            .map(|rect| rect.width())
            .filter(|value| *value > 0.0)
            .unwrap_or(180.0);
        let handle = cx.open_overlay_for(
            owner,
            OverlaySpec::anchored(self.root)
                .gap(4.0)
                .fit_content()
                .dismiss(DismissPolicy::All),
        );
        let background = theme.bg(BgToken::Container);
        let border = theme.border(BorderToken::Level1);
        let radius = theme.radius(RadiusToken::Default);
        cx.edit_layout(handle.root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.width = Length::px(width);
            layout.padding = Edges::all(4.0);
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(handle.root, |visual| {
            visual.background = background;
            visual.border_color = border;
            visual.corner_radius = Corners::all(radius);
            visual.shadow = Some(theme.shadow(ShadowToken::Two));
        });
        for row in &self.rows {
            cx.append(handle.root, *row);
        }
        value.open = Some(handle);
        state.set(value);
        self.render_options(cx, value);
        self.render_trigger(cx, value);
    }

    fn close(&self, cx: &mut Ctx<'_>, state: &Rc<Cell<SelectState>>) {
        let mut value = state.get();
        if let Some(handle) = value.open.take() {
            for row in &self.rows {
                cx.append(self.holder, *row);
            }
            cx.close_overlay(handle);
        }
        value.hovered = None;
        state.set(value);
        self.render_trigger(cx, value);
    }

    fn select(&self, cx: &mut Ctx<'_>, items: &[Arc<str>], index: usize, state: &Rc<Cell<SelectState>>) {
        let Some(item) = items.get(index).cloned() else {
            return;
        };
        let mut value = state.get();
        value.selected = Some(index);
        state.set(value);
        cx.set_text(self.label, item);
        self.close(cx, state);
    }
}

impl SelectWidget {
    fn new(items: Vec<Arc<str>>, state: Rc<Cell<SelectState>>) -> Self {
        Self {
            root: Element::default(),
            parts: SelectParts {
                root: Element::default(),
                label: Element::default(),
                arrow: Element::default(),
                holder: Element::default(),
                rows: Vec::new(),
            },
            items,
            state,
        }
    }
}

impl Widget for SelectWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from("请选择"),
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

        let holder = cx.create_child(root, NodeData::Div);
        let mut hidden = LayoutStyle::default();
        hidden.display = Display::None;
        cx.set_layout(holder, hidden);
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
            let mut text_visual = VisualStyle::default();
            text_visual.inherit_color = true;
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(text, LayoutStyle::default());
            cx.set_visual(text, text_visual);
            rows.push(row);
        }
        self.root = root;
        self.parts = SelectParts {
            root,
            label,
            arrow,
            holder,
            rows,
        };
        let state = self.state.get();
        self.parts.render_trigger(cx, state);
        self.parts.render_options(cx, state);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                if event.target == self.parts.root {
                    Some(self.parts.root)
                } else {
                    self.parts.rows.iter().copied().find(|row| *row == event.target)
                }
            }
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let mut state = self.state.get();
        if state.hovered != next {
            state.hovered = next;
            self.state.set(state);
            self.parts.render_trigger(cx, state);
            self.parts.render_options(cx, state);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } if *key == self.parts.root => {
                if self.state.get().open.is_some() {
                    self.parts.close(cx, &self.state);
                } else {
                    self.parts.open(cx, cx.widget_id(), &self.state);
                }
                true
            }
            RawCommand::OverlayDismiss { key, .. }
                if self.state.get().open.is_some_and(|handle| handle.key == *key) =>
            {
                self.parts.close(cx, &self.state);
                true
            }
            // 选项点击留给宿主：宿主读 `option_at(key)` 后调用 `select`。
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let state = self.state.get();
        self.parts.render_trigger(cx, state);
        self.parts.render_options(cx, state);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Select {
    fn kind(&self) -> &'static str {
        "<Select>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        if let Some(index) = (value as usize).checked_sub(0) {
            self.select(cx, index);
        }
    }
    fn index_of(&self, node: Element) -> Option<usize> {
        self.option_at(node)
    }
    fn row_node(&self, index: usize) -> Option<Element> {
        self.option_root(index)
    }
    fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        match index {
            Some(i) => self.select(cx, i),
            None => panic!("<Select> 没有空选中状态，`choose` 需要具体下标"),
        }
    }
}
