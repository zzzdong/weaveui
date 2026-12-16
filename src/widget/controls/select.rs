//! `select` 控件。
//!
//! 浮层归属控件实例：句柄通过 `Ctx::open_overlay_for` 代实例开层，
//! `OverlayDismiss` 仍回投给实例，卸载控件时浮层随之关闭。
//!
//! 选项集与选项行放在句柄与实例共享的 `Rc<RefCell<SelectState>>` 里，因此
//! `set_items` 可以同步重建行池（与 [`crate::widget::VirtualList`] 同一套写法）。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle,
    Length, NodeData, OverlaySpec, PointerEvents, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, ShadowToken, SizeToken, TextToken,
};

/// 没有选中项时触发器显示的文案。
const PLACEHOLDER: &str = "请选择";

/// 选择器值句柄。
#[derive(Debug, Clone)]
pub struct Select {
    /// 触发器根节点。
    pub root: Element,
    parts: SelectParts,
    state: Rc<RefCell<SelectState>>,
}

super::util::impl_widget_handle!(Select);

/// 选择器状态：选项、选项行、选中项、展开的浮层、悬停项。
#[derive(Debug, Default)]
pub(crate) struct SelectState {
    items: Vec<Arc<str>>,
    rows: Vec<Element>,
    selected: Option<usize>,
    open: Option<OverlayHandle>,
    hovered: Option<Element>,
    /// 选项集变了、行池还没重建。
    dirty_items: bool,
}

/// 触发器的固定零件：根、文案、箭头与隐藏 holder（选项行由 `SelectState` 持有）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct SelectParts {
    root: Element,
    label: Element,
    arrow: Element,
    holder: Element,
}

pub(crate) struct SelectWidget {
    root: Element,
    parts: SelectParts,
    state: Rc<RefCell<SelectState>>,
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
        let state = Rc::new(RefCell::new(SelectState {
            items,
            rows: Vec::new(),
            selected,
            open: None,
            hovered: None,
            dirty_items: false,
        }));
        let handle = cx.mount_control(parent, SelectWidget::new(Rc::clone(&state)));
        let root = handle.root;
        let (label, arrow, holder) = {
            let children = cx.node(root).expect("选择器根节点存在").child_nodes();
            (children[0], children[1], children[2])
        };
        let parts = SelectParts {
            root,
            label,
            arrow,
            holder,
        };
        if let Some(index) = selected {
            cx.set_text(label, Arc::clone(&state.borrow().items[index]));
        }
        Self { root, parts, state }
    }

    /// 当前选中文案。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> Option<String> {
        cx.node(self.parts.label).and_then(|node| match node.data() {
            NodeData::Text { content, .. } => Some(content.to_string()),
            _ => None,
        })
    }

    /// 当前选中的下标；直接返回权威的 `SelectState::selected`，避免用文案
    /// `position` 反查在重复选项或占位符同名时得到错误索引。
    #[must_use]
    pub fn selected(&self, _cx: &Ctx<'_>) -> Option<usize> {
        self.state.borrow().selected
    }

    /// 替换选项集并同步重建选项行。
    ///
    /// 选中项按新下标保留（越界清空）。行池由控件实例在下一 `tick` 重建，
    /// 保证新行仍归控件实例所有（宿主只写自己的逻辑子树）。
    pub fn set_items(&self, cx: &mut Ctx<'_>, items: &[&str]) {
        let selected_item = {
            let mut state = self.state.borrow_mut();
            state.items = items.iter().map(|item| Arc::from(*item)).collect();
            let count = state.items.len();
            state.selected = state.selected.filter(|index| *index < count);
            state.hovered = None;
            state.dirty_items = true;
            state.selected.and_then(|index| state.items.get(index).cloned())
        };
        match selected_item {
            Some(item) => cx.set_text(self.parts.label, item),
            // 选项集不再包含原选中项：触发器文案必须与 `selected()` 一起清空。
            None => cx.set_text(self.parts.label, PLACEHOLDER),
        }
        self.render(cx);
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
        self.state.borrow().rows.iter().position(|row| *row == node)
    }

    /// 选中项的行节点。
    #[must_use]
    pub fn option_root(&self, index: usize) -> Option<Element> {
        self.state.borrow().rows.get(index).copied()
    }

    /// 展开 / 收起：浮层归本控件实例，dismiss 仍回投给它。
    pub fn toggle(&self, cx: &mut Ctx<'_>) {
        if self.state.borrow().open.is_some() {
            self.parts.close(cx, &self.state);
        } else {
            self.parts.open(cx, &self.state);
        }
    }

    /// 展开。
    pub fn open(&self, cx: &mut Ctx<'_>) {
        self.parts.open(cx, &self.state);
    }

    /// 收起。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        self.parts.close(cx, &self.state);
    }

    /// 选中某一项：更新文案并收起。
    pub fn select(&self, cx: &mut Ctx<'_>, index: usize) {
        self.parts.select(cx, index, &self.state);
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        self.parts.render(cx, &self.state.borrow());
    }
}

/// 建一行选项（触发器隐藏 holder 里的固定结构：行 + 文本）。
fn create_option_row(cx: &mut Ctx<'_>, holder: Element, label: &Arc<str>) -> Element {
    let theme = cx.theme_shared();
    let row = cx.create_child(holder, NodeData::Div);
    let text = cx.create_child(
        row,
        NodeData::Text {
            content: Arc::clone(label),
            font: font_spec(theme.font(FontToken::BodyMedium)),
        },
    );
    let mut text_visual = VisualStyle::default();
    text_visual.inherit_color = true;
    text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
    cx.set_layout(text, LayoutStyle::default());
    cx.set_visual(text, text_visual);
    row
}

impl SelectParts {
    /// 用控件实例自己的 `Ctx` 重建行池：新行归实例，宿主的 `sync` 才不会越权。
    fn reconcile(&self, cx: &mut Ctx<'_>, state: &Rc<RefCell<SelectState>>) {
        let old_rows = {
            let mut value = state.borrow_mut();
            value.dirty_items = false;
            std::mem::take(&mut value.rows)
        };
        for row in old_rows {
            cx.remove(row);
        }
        let labels = state.borrow().items.clone();
        let mut rows = Vec::with_capacity(labels.len());
        for label in &labels {
            rows.push(create_option_row(cx, self.holder, label));
        }
        state.borrow_mut().rows = rows;
        self.render(cx, &state.borrow());
    }

    fn render(&self, cx: &mut Ctx<'_>, state: &SelectState) {
        self.render_trigger(cx, state);
        self.render_options(cx, state);
    }

    fn render_trigger(&self, cx: &mut Ctx<'_>, state: &SelectState) {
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

    fn render_options(&self, cx: &mut Ctx<'_>, state: &SelectState) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let selected_bg = theme.brand(Shade::Light);
        let hover_bg = theme.bg(BgToken::ContainerHover);
        let brand = theme.text(TextToken::Brand);
        let primary = theme.text(TextToken::Primary);
        for (index, row) in state.rows.iter().enumerate() {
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

    fn open(&self, cx: &mut Ctx<'_>, state: &Rc<RefCell<SelectState>>) {
        {
            let value = state.borrow();
            if value.open.is_some() || value.rows.is_empty() {
                return;
            }
        }
        let theme = cx.theme_shared();
        let width = cx
            .bounds(self.root)
            .map(|rect| rect.width())
            .filter(|value| *value > 0.0)
            .unwrap_or(180.0);
        let owner = cx.handle_of(self.root).id;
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
        let rows = state.borrow().rows.clone();
        for row in &rows {
            cx.append(handle.root, *row);
        }
        state.borrow_mut().open = Some(handle);
        self.render(cx, &state.borrow());
    }

    fn close(&self, cx: &mut Ctx<'_>, state: &Rc<RefCell<SelectState>>) {
        let handle = state.borrow_mut().open.take();
        if let Some(handle) = handle {
            let rows = state.borrow().rows.clone();
            for row in &rows {
                cx.append(self.holder, *row);
            }
            cx.close_overlay(handle);
        }
        state.borrow_mut().hovered = None;
        self.render(cx, &state.borrow());
    }

    fn select(&self, cx: &mut Ctx<'_>, index: usize, state: &Rc<RefCell<SelectState>>) {
        let Some(item) = state.borrow().items.get(index).cloned() else {
            return;
        };
        state.borrow_mut().selected = Some(index);
        cx.set_text(self.label, item);
        self.close(cx, state);
    }
}

impl SelectWidget {
    fn new(state: Rc<RefCell<SelectState>>) -> Self {
        Self {
            root: Element::default(),
            parts: SelectParts {
                root: Element::default(),
                label: Element::default(),
                arrow: Element::default(),
                holder: Element::default(),
            },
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
                content: Arc::from(PLACEHOLDER),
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

        let labels = self.state.borrow().items.clone();
        let mut rows = Vec::with_capacity(labels.len());
        for item in &labels {
            rows.push(create_option_row(cx, holder, item));
        }

        self.root = root;
        self.parts = SelectParts {
            root,
            label,
            arrow,
            holder,
        };
        self.state.borrow_mut().rows = rows;
        self.parts.render(cx, &self.state.borrow());
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                if event.target == self.parts.root {
                    Some(self.parts.root)
                } else {
                    let state = self.state.borrow();
                    state.rows.iter().copied().find(|row| *row == event.target)
                }
            }
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let changed = {
            let mut state = self.state.borrow_mut();
            if state.hovered == next {
                false
            } else {
                state.hovered = next;
                true
            }
        };
        if changed {
            self.parts.render(cx, &self.state.borrow());
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } if *key == self.parts.root => {
                if self.state.borrow().open.is_some() {
                    self.parts.close(cx, &self.state);
                } else {
                    self.parts.open(cx, &self.state);
                }
                true
            }
            RawCommand::OverlayDismiss { key, .. }
                if self.state.borrow().open.is_some_and(|handle| handle.key == *key) =>
            {
                self.parts.close(cx, &self.state);
                true
            }
            // 选项点击留给宿主：宿主读 `option_at(key)` 后调用 `select`。
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.parts.render(cx, &self.state.borrow());
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        if self.state.borrow().dirty_items {
            self.parts.reconcile(cx, &self.state);
        }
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
        self.select(cx, value.max(0.0) as usize);
    }
    fn set_items(&mut self, cx: &mut Ctx<'_>, items: &[&str]) {
        Select::set_items(self, cx, items);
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
