//! `radio_group` 控件。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, PaddingLr, Shade, SizeToken, TextToken};

/// 单选项组值句柄。
#[derive(Debug, Clone)]
pub struct RadioGroup {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    rows: Vec<(Element, Element)>,
}

struct RadioRow {
    row: Element,
    ring: Element,
    dot: Option<Element>,
}

enum RadioMsg {
    Select(usize),
}

pub(crate) struct RadioGroupWidget {
    root: Element,
    labels: Vec<Arc<str>>,
    rows: Vec<RadioRow>,
    selected: usize,
    hovered: Option<Element>,
}

impl RadioGroup {
    /// 在父节点下建一组单选项（`selected` 越界落到第 0 项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, options: &[&str], selected: usize) -> Self {
        let labels: Vec<Arc<str>> = options.iter().map(|label| Arc::from(*label)).collect();
        let handle = cx.mount_control(parent, RadioGroupWidget::new(labels, selected));
        Self {
            id: handle.id,
            root: handle.root,
            rows: radio_rows(cx, handle.root),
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
        cx.tell(self.id, RadioMsg::Select(index));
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
    fn new(labels: Vec<Arc<str>>, selected: usize) -> Self {
        Self {
            root: Element::default(),
            labels,
            rows: Vec::new(),
            selected,
            hovered: None,
        }
    }

    fn ring_style(&self, cx: &Ctx<'_>, position: usize) -> Style {
        let theme = cx.theme();
        let icon = theme.px(SizeToken::Icon);
        let mut ring = Style::default();
        ring.layout.width = Length::px(icon);
        ring.layout.height = Length::px(icon);
        ring.layout.align_items = AlignItems::Center;
        ring.layout.justify_content = JustifyContent::Center;
        ring.layout.border = Edges::all(1.0);
        ring.visual.corner_radius = Corners::all(icon / 2.0);
        ring.visual.background = theme.bg(BgToken::Container);
        ring.visual.pointer_events = PointerEvents::None;
        let hovered = self.hovered == self.rows.get(position).map(|row| row.row);
        ring.visual.border_color = if position == self.selected || hovered {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        ring
    }

    fn apply_rings(&self, cx: &mut Ctx<'_>) {
        for position in 0..self.rows.len() {
            let parts = self.ring_style(cx, position);
            cx.set_layout(self.rows[position].ring, parts.layout);
            cx.set_visual(self.rows[position].ring, parts.visual);
        }
    }

    fn select(&mut self, cx: &mut Ctx<'_>, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        self.selected = index;
        self.apply_rings(cx);
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        for (position, row) in self.rows.iter_mut().enumerate() {
            let selected = position == index;
            match (selected, row.dot) {
                (true, None) => {
                    let dot = cx.create_child(row.ring, NodeData::Div);
                    let mut core = Style::default();
                    core.layout.width = Length::px(icon / 2.0);
                    core.layout.height = Length::px(icon / 2.0);
                    core.visual.background = theme.brand(Shade::Base);
                    core.visual.corner_radius = Corners::all(icon / 4.0);
                    core.visual.pointer_events = PointerEvents::None;
                    cx.set_layout(dot, core.layout);
                    cx.set_visual(dot, core.visual);
                    row.dot = Some(dot);
                }
                (false, Some(dot)) => {
                    cx.remove(dot);
                    row.dot = None;
                }
                _ => {}
            }
        }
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
        cx.set_visual(root, column.visual);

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
            self.rows.push(RadioRow { row, ring, dot: None });
        }
        self.root = root;
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.select(cx, self.selected);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.rows.iter().find(|row| row.row == event.target).map(|row| row.row),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_rings(cx);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_rings(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(RadioMsg::Select(index)) = msg.downcast_ref::<RadioMsg>() else {
            return false;
        };
        self.select(cx, *index);
        true
    }
}
