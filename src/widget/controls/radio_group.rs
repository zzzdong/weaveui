//! `radio_group` 控件。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list, usize_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, PaddingLr, Shade, SizeToken, TextToken};

/// 单选项组值句柄。
#[derive(Debug, Clone)]
pub struct RadioGroup {
    /// 根节点。
    pub root: Element,
    rows: Vec<(Element, Element)>,
    state: Rc<Cell<RadioState>>,
}

super::util::impl_widget_handle!(RadioGroup);

/// 单选状态：选中下标 + 悬停行。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct RadioState {
    selected: usize,
    hovered: Option<Element>,
}

pub(crate) struct RadioGroupWidget {
    root: Element,
    labels: Vec<Arc<str>>,
    rows: Vec<(Element, Element)>,
    state: Rc<Cell<RadioState>>,
}

impl RadioGroup {
    /// 从 XML 属性创建单选组。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let options = item_list(attrs);
        let options_refs: Vec<&str> = options.iter().map(|s| s.as_str()).collect();
        let selected = usize_attr(attrs, "selected", 0);
        Self::build(cx, parent, &options_refs, selected)
    }

    /// 在父节点下建一组单选项（`selected` 越界落到第 0 项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, options: &[&str], selected: usize) -> Self {
        let labels: Vec<Arc<str>> = options.iter().map(|label| Arc::from(*label)).collect();
        let state = Rc::new(Cell::new(RadioState::default()));
        let handle = cx.mount_control(parent, RadioGroupWidget::new(labels, Rc::clone(&state)));
        let rows = radio_rows(cx, handle.root);
        let initial = RadioState {
            selected: selected.min(rows.len().saturating_sub(1)),
            hovered: None,
        };
        state.set(initial);
        Self::render(cx, &rows, initial);
        Self::write_dots(cx, &rows, initial.selected);
        Self {
            root: handle.root,
            rows,
            state,
        }
    }

    /// 某一行的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|(row, _)| *row)
    }

    /// 某一行的圆环节点（样式探针 / 测试用）。
    #[must_use]
    pub fn ring_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|(_, ring)| *ring)
    }

    /// 命中哪一行（命中节点穿透后落在行根上）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|(row, _)| *row == node)
    }

    /// 选中某一行（越界忽略）。
    pub fn select(&self, cx: &mut Ctx<'_>, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        let mut state = self.state.get();
        state.selected = index;
        self.state.set(state);
        Self::render(cx, &self.rows, state);
        Self::write_dots(cx, &self.rows, index);
    }

    fn render(cx: &mut Ctx<'_>, rows: &[(Element, Element)], state: RadioState) {
        for (position, (row, ring)) in rows.iter().enumerate() {
            Self::render_ring(cx, rows, position, *row, *ring, state);
        }
    }

    fn render_ring(
        cx: &mut Ctx<'_>,
        rows: &[(Element, Element)],
        position: usize,
        row: Element,
        ring: Element,
        state: RadioState,
    ) {
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let hovered = state.hovered == rows.get(position).map(|(row, _)| *row);
        let border = if position == state.selected || hovered {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        let background = theme.bg(BgToken::Container);
        cx.edit_layout(row, |layout| layout.direction = FlexDirection::Row);
        cx.edit_visual(row, |visual| visual.cursor = Cursor::Pointer);
        cx.edit_layout(ring, |layout| {
            layout.width = Length::px(icon);
            layout.height = Length::px(icon);
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Center;
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(ring, |visual| {
            visual.corner_radius = Corners::all(icon / 2.0);
            visual.background = background;
            visual.pointer_events = PointerEvents::None;
            visual.border_color = border;
        });
    }

    /// 选中项挂一个小圆点，未选中项摘掉。
    fn write_dots(cx: &mut Ctx<'_>, rows: &[(Element, Element)], selected: usize) {
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let color = theme.brand(Shade::Base);
        for (position, (_, ring)) in rows.iter().enumerate() {
            let existing = cx.node(*ring).and_then(|node| node.child_nodes().first().copied());
            match (position == selected, existing) {
                (true, None) => {
                    let dot = cx.create_child(*ring, NodeData::Div);
                    let mut core = Style::default();
                    core.layout.width = Length::px(icon / 2.0);
                    core.layout.height = Length::px(icon / 2.0);
                    core.visual.background = color;
                    core.visual.corner_radius = Corners::all(icon / 4.0);
                    core.visual.pointer_events = PointerEvents::None;
                    cx.set_layout(dot, core.layout);
                    cx.set_visual(dot, core.visual);
                }
                (false, Some(dot)) => cx.remove(dot),
                // 主题切换后已有圆点也要重写托管字段，否则圆点留着旧主题色。
                (true, Some(dot)) => cx.edit_visual(dot, |visual| visual.background = color),
                (false, None) => {}
            }
        }
    }
}

fn radio_rows(cx: &Ctx<'_>, root: Element) -> Vec<(Element, Element)> {
    let Some(node) = cx.node(root) else {
        return Vec::new();
    };
    node.child_nodes()
        .iter()
        .filter_map(|row| Some((*row, *cx.node(*row)?.child_nodes().first()?)))
        .collect()
}

impl RadioGroupWidget {
    fn new(labels: Vec<Arc<str>>, state: Rc<Cell<RadioState>>) -> Self {
        Self {
            root: Element::default(),
            labels,
            rows: Vec::new(),
            state,
        }
    }

    fn render_all(&mut self, cx: &mut Ctx<'_>) {
        let state = self.state.get();
        let rows = self.rows.clone();
        RadioGroup::render(cx, &rows, state);
    }
}

impl Widget for RadioGroupWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let root = cx.create(NodeData::Div);
        let mut column = Style::default();
        column.layout.direction = FlexDirection::Column;
        column.layout.gap = Size::new(8.0, 8.0);
        cx.set_layout(root, column.layout);

        for label in std::mem::take(&mut self.labels) {
            let row = cx.create_child(root, NodeData::Div);
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.gap = Size::new(gap, gap);
            visual.cursor = Cursor::Pointer;
            cx.set_layout(row, layout);
            cx.set_visual(row, visual);

            let ring = cx.create_child(row, NodeData::Div);
            let mut ring_layout = LayoutStyle::default();
            let mut ring_visual = VisualStyle::default();
            ring_layout.width = Length::px(icon);
            ring_layout.height = Length::px(icon);
            ring_layout.align_items = AlignItems::Center;
            ring_layout.justify_content = JustifyContent::Center;
            ring_layout.border = Edges::all(1.0);
            ring_visual.corner_radius = Corners::all(icon / 2.0);
            ring_visual.background = theme.bg(BgToken::Container);
            ring_visual.pointer_events = PointerEvents::None;
            cx.set_layout(ring, ring_layout);
            cx.set_visual(ring, ring_visual);

            let mut text_visual = VisualStyle::default();
            text_visual.color = theme.text(TextToken::Primary);
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: label,
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(text, LayoutStyle::default());
            cx.set_visual(text, text_visual);
            self.rows.push((row, ring));
        }
        self.root = root;
        self.render_all(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self
                .rows
                .iter()
                .find(|(row, _)| *row == event.target)
                .map(|(row, _)| *row),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let mut state = self.state.get();
        if state.hovered != next {
            state.hovered = next;
            self.state.set(state);
            self.render_all(cx);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render_all(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for RadioGroup {
    fn kind(&self) -> &'static str {
        "<RadioGroup>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.select(cx, value as usize);
    }
    fn index_of(&self, node: Element) -> Option<usize> {
        RadioGroup::index_of(self, node)
    }
    fn row_node(&self, index: usize) -> Option<Element> {
        self.row_root(index)
    }
    fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        match index {
            Some(i) => self.select(cx, i),
            None => panic!("<RadioGroup> 没有空选中状态，`choose` 需要具体下标"),
        }
    }
}
