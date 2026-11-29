//! `list` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, BorderToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData, Style, TextVerticalAnchor,
    UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::Edges;
use std::sync::Arc;

/// 可滚动列表：行句柄 `Vec<Element>`，选中态直接改行样式。
///
/// 迁移期不做虚拟化（v1 按滚动窗口只声明可见行）；行数很大时再补。
pub struct List {
    /// 根节点（`ScrollView`）。
    pub root: Element,
    rows: Vec<ListRow>,
    selected: Option<usize>,
    hovered: Option<Element>,
}

struct ListRow {
    row: Element,
    label: Element,
}

impl List {
    /// 在父节点下建一个列表（默认 240×160、行高 32）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], selected: Option<usize>) -> Self {
        let theme = cx.theme_shared();
        let row_height = 32.0;
        let scrollbar = crate::dom::ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: crate::dom::ScrollbarVisibility::Auto,
        };
        let root = cx.create_child(
            parent,
            NodeData::Scroll {
                axis: crate::dom::ScrollAxis::Vertical,
                scrollbar,
            },
        );
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(160.0);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let mut rows = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let row = cx.create_child(root, NodeData::Div);
            let mut row_layout = LayoutStyle::default();
            let mut row_visual = VisualStyle::default();
            row_layout.direction = FlexDirection::Row;
            row_layout.align_items = AlignItems::Center;
            row_layout.height = Length::px(row_height);
            row_layout.padding = Edges::new(0.0, padding, 0.0, padding);
            if index + 1 < items.len() {
                row_layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
                row_visual.border_color = theme.border(BorderToken::Level1);
            }
            cx.set_layout(row, row_layout);
            cx.set_visual(row, row_visual.clone());

            let label_layout = LayoutStyle::default();

            let mut label_visual = VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::from(*item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label, label_layout);
            cx.set_visual(label, label_visual.clone());
            rows.push(ListRow { row, label });
        }

        let mut list = Self {
            root,
            rows,
            selected: None,
            hovered: None,
        };
        list.select(cx, selected);
        list
    }

    /// 当前选中项。
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 是否选中该项。
    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected == Some(index)
    }

    /// 某一行的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|row| row.row)
    }

    /// 命中哪一行（命中行内文字时也算该行）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|row| row.row == node || row.label == node)
    }

    /// 选中某一行（`None` 清空）。
    pub fn select(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        self.selected = index.filter(|index| *index < self.rows.len());
        self.apply_rows(cx);
    }

    fn row_style(&self, cx: &Ctx<'_>, position: usize) -> Style {
        let theme = cx.theme();
        let active = self.selected == Some(position);
        let hovered = self.hovered == self.rows.get(position).map(|row| row.row);
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.height = Length::px(32.0);
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        if position + 1 < self.rows.len() {
            layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
            visual.border_color = theme.border(BorderToken::Level1);
        }
        visual.cursor = Cursor::Pointer;
        if active {
            visual.background = theme.brand(Shade::Light);
            visual.color = theme.text(TextToken::Brand);
        } else {
            visual.color = theme.text(TextToken::Primary);
            if hovered {
                visual.background = theme.bg(BgToken::ContainerHover);
            }
        }
        Style { layout, visual }
    }

    fn apply_rows(&self, cx: &mut Ctx<'_>) {
        for position in 0..self.rows.len() {
            {
                let parts = self.row_style(cx, position);
                cx.set_layout(self.rows[position].row, parts.layout);
                cx.set_visual(self.rows[position].row, parts.visual);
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
        self.apply_rows(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建行样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_rows(cx);
    }
}
