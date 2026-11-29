//! `radio_group` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, BorderToken, FontToken, PaddingLr, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges, Size};
use std::sync::Arc;

/// 单选项组：行节点自己持有，选中态靠插入/删除圆点表达。
pub struct RadioGroup {
    /// 根节点。
    pub root: Element,
    rows: Vec<RadioRow>,
    selected: usize,
    hovered: Option<Element>,
}

struct RadioRow {
    row: Element,
    ring: Element,
    dot: Option<Element>,
}

impl RadioGroup {
    /// 在父节点下建一组单选项（`selected` 越界落到第 0 项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, options: &[&str], selected: usize) -> Self {
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let root = cx.create_child(parent, NodeData::Div);
        let mut column = Style::default();
        column.layout.direction = FlexDirection::Column;
        column.layout.gap = Size::new(8.0, 8.0);
        {
            let parts = column;
            cx.set_layout(root, parts.layout);
            cx.set_visual(root, parts.visual);
        }

        let mut rows = Vec::with_capacity(options.len());
        for label in options {
            let row = cx.create_child(root, NodeData::Div);
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.gap = Size::new(gap, gap);
            visual.cursor = Cursor::Pointer;
            cx.set_layout(row, layout);
            cx.set_visual(row, visual.clone());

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
            cx.set_visual(ring, ring_visual.clone());

            let text_layout = LayoutStyle::default();

            let mut text_visual = VisualStyle::default();
            text_visual.color = theme.text(TextToken::Primary);
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::from(*label),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(text, text_layout);
            cx.set_visual(text, text_visual.clone());

            rows.push(RadioRow { row, ring, dot: None });
        }

        let mut group = Self {
            root,
            rows,
            selected: 0,
            hovered: None,
        };
        group.select(cx, selected);
        group
    }

    /// 当前选中项。
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// 某一行是否处于选中态（圆点存在即选中）。
    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.rows.get(index).is_some_and(|row| row.dot.is_some())
    }

    /// 某一行的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|row| row.row)
    }

    /// 某一行的圆环节点（样式探针 / 测试用）。
    #[must_use]
    pub fn ring_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|row| row.ring)
    }

    /// 命中哪一行（命中节点穿透后落在行根上）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|row| row.row == node)
    }

    /// 选中某一行（越界忽略）。
    pub fn select(&mut self, cx: &mut Ctx<'_>, index: usize) {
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
                    {
                        let parts = core;
                        cx.set_layout(dot, parts.layout);
                        cx.set_visual(dot, parts.visual);
                    }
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
            {
                let parts = self.ring_style(cx, position);
                cx.set_layout(self.rows[position].ring, parts.layout);
                cx.set_visual(self.rows[position].ring, parts.visual);
            }
        }
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.index_of(event.target).and_then(|index| self.row_root(index)),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next == self.hovered {
            // 与本控件无关的进出（target 不在任何行上）：放行给后面的控件。
            return if next.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = next;
        self.apply_rings(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建圆环样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_rings(cx);
    }
}
