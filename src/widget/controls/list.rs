//! `list` 控件。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData, Style, TextVerticalAnchor,
    UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::Edges;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};

/// 可滚动列表值句柄。
#[derive(Debug, Clone)]
pub struct List {
    id: WidgetId,
    /// 根节点（`ScrollView`）。
    pub root: Element,
    rows: Vec<(Element, Element)>,
}

struct ListRow {
    row: Element,
    label: Element,
}

enum ListMsg {
    Select(Option<usize>),
}

pub(crate) struct ListWidget {
    root: Element,
    items: Vec<Arc<str>>,
    rows: Vec<ListRow>,
    selected: Option<usize>,
    hovered: Option<Element>,
}

impl List {
    /// 在父节点下建一个列表（默认 240×160、行高 32）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], selected: Option<usize>) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let handle = cx.mount_control(parent, ListWidget::new(items, selected));
        Self {
            id: handle.id,
            root: handle.root,
            rows: list_rows(cx, handle.root),
        }
    }

    /// 某一行的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|(row, _)| *row)
    }

    /// 命中哪一行（命中行内文字时也算该行）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|(row, label)| *row == node || *label == node)
    }

    /// 选中某一行（`None` 清空）。
    pub fn select(&self, cx: &mut Ctx<'_>, index: Option<usize>) {
        cx.tell(self.id, ListMsg::Select(index));
    }
}

fn list_rows(cx: &Ctx<'_>, root: Element) -> Vec<(Element, Element)> {
    let Some(node) = cx.node(root) else {
        return Vec::new();
    };
    node.child_nodes()
        .iter()
        .filter_map(|row| Some((*row, *cx.node(*row)?.child_nodes().first()?)))
        .collect()
}

impl ListWidget {
    fn new(items: Vec<Arc<str>>, selected: Option<usize>) -> Self {
        Self {
            root: Element::default(),
            items,
            rows: Vec::new(),
            selected,
            hovered: None,
        }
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
            let parts = self.row_style(cx, position);
            cx.set_layout(self.rows[position].row, parts.layout);
            cx.set_visual(self.rows[position].row, parts.visual);
        }
    }

    fn select(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        self.selected = index.filter(|index| *index < self.rows.len());
        self.apply_rows(cx);
    }
}

impl Widget for ListWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let scrollbar = crate::dom::ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: crate::dom::ScrollbarVisibility::Auto,
        };
        let root = cx.create(NodeData::Scroll {
            axis: crate::dom::ScrollAxis::Vertical,
            scrollbar,
        });
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(160.0);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        for (index, item) in self.items.iter().enumerate() {
            let row = cx.create_child(root, NodeData::Div);
            let mut row_layout = LayoutStyle::default();
            let mut row_visual = VisualStyle::default();
            row_layout.direction = FlexDirection::Row;
            row_layout.align_items = AlignItems::Center;
            row_layout.height = Length::px(32.0);
            row_layout.padding = Edges::new(0.0, padding, 0.0, padding);
            if index + 1 < self.items.len() {
                row_layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
                row_visual.border_color = theme.border(BorderToken::Level1);
            }
            cx.set_layout(row, row_layout);
            cx.set_visual(row, row_visual);

            let mut label_visual = VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label, LayoutStyle::default());
            cx.set_visual(label, label_visual);
            self.rows.push(ListRow { row, label });
        }
        self.root = root;
        self.selected = self.selected.filter(|index| *index < self.rows.len());
        self.apply_rows(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self
                .rows
                .iter()
                .find(|row| row.row == event.target || row.label == event.target)
                .map(|row| row.row),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_rows(cx);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_rows(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(ListMsg::Select(index)) = msg.downcast_ref::<ListMsg>() else {
            return false;
        };
        self.select(cx, *index);
        true
    }
}
