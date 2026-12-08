//! `list` 控件。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Length, NodeData, TextVerticalAnchor, UiEvent, UiEventKind,
};
use crate::geom::Edges;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};

/// 可滚动列表值句柄。
#[derive(Debug, Clone)]
pub struct List {
    /// 根节点（`ScrollView`）。
    pub root: Element,
    rows: Vec<(Element, Element)>,
    state: Rc<Cell<ListState>>,
}

super::util::impl_widget_handle!(List);

/// 列表状态：选中行与悬停行（悬停是元素比较，选中是下标）。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ListState {
    selected: Option<usize>,
    hovered: Option<Element>,
}

pub(crate) struct ListWidget {
    root: Element,
    items: Vec<Arc<str>>,
    rows: Vec<(Element, Element)>,
    state: Rc<Cell<ListState>>,
}

impl List {
    /// 从 XML 属性创建列表。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let items = item_list(attrs);
        let items_refs: Vec<&str> = items.iter().map(|s| s.as_str()).collect();
        let selected = crate::widget::controls::util::attr(attrs, "selected").and_then(|v| v.parse::<usize>().ok());
        Self::build(cx, parent, &items_refs, selected)
    }

    /// 在父节点下建一个列表（默认 240×160、行高 32）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], selected: Option<usize>) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let state = Rc::new(Cell::new(ListState::default()));
        let handle = cx.mount_control(parent, ListWidget::new(items, Rc::clone(&state)));
        let rows = list_rows(cx, handle.root);
        let initial = ListState {
            selected: selected.filter(|index| *index < rows.len()),
            hovered: None,
        };
        state.set(initial);
        for position in 0..rows.len() {
            ListWidget::render_row(cx, &rows, position, initial);
        }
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

    /// 命中哪一行（命中行内文字时也算该行）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows.iter().position(|(row, label)| *row == node || *label == node)
    }

    /// 选中某一行（`None` 清空）。
    pub fn select(&self, cx: &mut Ctx<'_>, index: Option<usize>) {
        let mut state = self.state.get();
        state.selected = index.filter(|index| *index < self.rows.len());
        self.state.set(state);
        for position in 0..self.rows.len() {
            ListWidget::render_row(cx, &self.rows, position, state);
        }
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
    fn new(items: Vec<Arc<str>>, state: Rc<Cell<ListState>>) -> Self {
        Self {
            root: Element::default(),
            items,
            rows: Vec::new(),
            state,
        }
    }

    fn render_row(cx: &mut Ctx<'_>, rows: &[(Element, Element)], position: usize, state: ListState) {
        let theme = cx.theme_shared();
        let active = state.selected == Some(position);
        let hovered = state.hovered == rows.get(position).map(|(row, _)| *row);
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let row = rows[position].0;
        let border_color = theme.border(BorderToken::Level1);
        let active_bg = theme.brand(Shade::Light);
        let hover_bg = theme.bg(BgToken::ContainerHover);
        let color = if active {
            theme.text(TextToken::Brand)
        } else {
            theme.text(TextToken::Primary)
        };
        cx.edit_layout(row, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(32.0);
            layout.padding = Edges::new(0.0, padding, 0.0, padding);
            layout.border = if position + 1 < rows.len() {
                Edges::new(0.0, 0.0, 1.0, 0.0)
            } else {
                Edges::all(0.0)
            };
        });
        cx.edit_visual(row, |visual| {
            visual.border_color = border_color;
            visual.cursor = Cursor::Pointer;
            visual.background = if active {
                active_bg
            } else if hovered {
                hover_bg
            } else {
                crate::geom::Color::TRANSPARENT
            };
            visual.color = color;
        });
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
        let mut layout = crate::dom::LayoutStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(160.0);
        cx.set_layout(root, layout);
        let background = theme.bg(BgToken::SpecialComponent);
        cx.edit_visual(root, |visual| visual.background = background);

        for item in &self.items {
            let row = cx.create_child(root, NodeData::Div);
            let mut label_visual = crate::dom::VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label, crate::dom::LayoutStyle::default());
            cx.set_visual(label, label_visual);
            self.rows.push((row, label));
        }
        self.root = root;
        let state = self.state.get();
        for position in 0..self.rows.len() {
            Self::render_row(cx, &self.rows, position, state);
        }
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self
                .rows
                .iter()
                .find(|(row, label)| *row == event.target || *label == event.target)
                .map(|(row, _)| *row),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let mut state = self.state.get();
        if state.hovered != next {
            state.hovered = next;
            self.state.set(state);
            for position in 0..self.rows.len() {
                Self::render_row(cx, &self.rows, position, state);
            }
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let state = self.state.get();
        for position in 0..self.rows.len() {
            Self::render_row(cx, &self.rows, position, state);
        }
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for List {
    fn kind(&self) -> &'static str {
        "<List>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.select(cx, Some(value as usize));
    }
    fn index_of(&self, node: Element) -> Option<usize> {
        List::index_of(self, node)
    }
    fn row_node(&self, index: usize) -> Option<Element> {
        self.row_root(index)
    }
    fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        self.select(cx, index);
    }
}
