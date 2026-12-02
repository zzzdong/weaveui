//! 虚拟列表：只挂载可见行，滚动时复用行节点并重绑数据。

use std::any::Any;
use std::ops::Range;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData, PointerEvents,
    RawCommand, ScrollAxis, ScrollbarDecl, ScrollbarVisibility, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
    WidgetId,
};
use crate::geom::Edges;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};

const OVERSCAN: usize = 2;

/// 虚拟列表向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualListAction {
    /// 点击了某个逻辑下标。
    Selected(usize),
}

/// 虚拟列表值句柄。
#[derive(Debug, Clone)]
pub struct VirtualList {
    id: WidgetId,
    /// 根节点（`ScrollView`）。
    pub root: Element,
    rows: Vec<(Element, Element)>,
    items: Vec<Arc<str>>,
}

enum VirtualListMsg {
    Items(Vec<Arc<str>>),
    Item(usize, Arc<str>),
    Select(Option<usize>),
}

struct VirtualRow {
    row: Element,
    label: Element,
}

pub(crate) struct VirtualListWidget {
    root: Element,
    top: Element,
    bottom: Element,
    rows: Vec<VirtualRow>,
    items: Vec<Arc<str>>,
    row_height: f64,
    pool: usize,
    selected: Option<usize>,
    hovered: Option<usize>,
    window: Range<usize>,
}

impl VirtualList {
    /// 在父节点下建一个虚拟列表。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], row_height: f64, height: f64) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let handle = cx.mount_control(
            parent,
            VirtualListWidget::new(items.clone(), row_height.max(1.0), height),
        );
        let root = handle.root;
        let children = cx.node(root).expect("虚拟列表根节点存在").child_nodes();
        let mut rows = Vec::new();
        for row in &children[1..children.len() - 1] {
            if let Some(label) = cx.node(*row).and_then(|node| node.child_nodes().first().copied()) {
                rows.push((*row, label));
            }
        }
        Self {
            id: handle.id,
            root,
            rows,
            items,
        }
    }

    /// 总行数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否没有数据。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 行池槽位（固定节点，测试 / 诊断用）。
    #[must_use]
    pub fn row_slot(&self, slot: usize) -> Option<Element> {
        self.rows.get(slot).map(|(row, _)| *row)
    }

    /// 行池大小。
    #[must_use]
    pub fn pool_len(&self) -> usize {
        self.rows.len()
    }

    /// 替换数据并重绑当前窗口。
    pub fn set_items(&self, cx: &mut Ctx<'_>, items: &[&str]) {
        cx.tell(
            self.id,
            VirtualListMsg::Items(items.iter().map(|item| Arc::from(*item)).collect()),
        );
    }

    /// 更新单项文本；不在当前窗口时只改数据。
    pub fn set_item(&self, cx: &mut Ctx<'_>, index: usize, text: &str) {
        cx.tell(self.id, VirtualListMsg::Item(index, Arc::from(text)));
    }

    /// 选中某一逻辑下标（`None` 清空）。
    pub fn select(&self, cx: &mut Ctx<'_>, index: Option<usize>) {
        cx.tell(self.id, VirtualListMsg::Select(index));
    }
}

impl VirtualListWidget {
    fn new(items: Vec<Arc<str>>, row_height: f64, height: f64) -> Self {
        let pool = ((height.max(row_height) / row_height).ceil() as usize).max(1) + OVERSCAN;
        Self {
            root: Element::default(),
            top: Element::default(),
            bottom: Element::default(),
            rows: Vec::new(),
            items,
            row_height,
            pool,
            selected: None,
            hovered: None,
            window: 0..0,
        }
    }

    fn rebind(&mut self, cx: &mut Ctx<'_>, first: usize) {
        let total = self.items.len();
        let pool = self.rows.len();
        let first = first.min(total.saturating_sub(pool));
        self.window = first..(first + pool).min(total);
        cx.set_layout(
            self.top,
            LayoutStyle {
                height: Length::px(first as f64 * self.row_height),
                ..LayoutStyle::default()
            },
        );
        cx.set_layout(
            self.bottom,
            LayoutStyle {
                height: Length::px((total - self.window.end) as f64 * self.row_height),
                ..LayoutStyle::default()
            },
        );
        for (slot, row) in self.rows.iter().enumerate() {
            let index = first + slot;
            if index < total {
                cx.set_text(row.label, Arc::clone(&self.items[index]));
            }
        }
        self.apply_window(cx);
    }

    fn apply_window(&self, cx: &mut Ctx<'_>) {
        let total = self.items.len();
        for (slot, row) in self.rows.iter().enumerate() {
            let index = self.window.start + slot;
            let (layout, visual) = self.row_parts(cx, index, index < total);
            cx.set_layout(row.row, layout);
            cx.set_visual(row.row, visual);
        }
    }

    fn row_parts(&self, cx: &Ctx<'_>, index: usize, mounted: bool) -> (LayoutStyle, VisualStyle) {
        let theme = cx.theme();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        if !mounted {
            layout.display = Display::None;
            return (layout, visual);
        }
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.height = Length::px(self.row_height);
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        if index + 1 < self.items.len() {
            layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
            visual.border_color = theme.border(BorderToken::Level1);
        }
        visual.cursor = Cursor::Pointer;
        if self.selected == Some(index) {
            visual.background = theme.brand(Shade::Light);
            visual.color = theme.text(TextToken::Brand);
        } else {
            visual.color = theme.text(TextToken::Primary);
            if self.hovered == Some(index) {
                visual.background = theme.bg(BgToken::ContainerHover);
            }
        }
        (layout, visual)
    }

    fn index_of(&self, node: Element) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(slot, row)| (row.row == node || row.label == node).then_some(self.window.start + slot))
    }
}

impl Widget for VirtualListWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let scrollbar = ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: ScrollbarVisibility::Auto,
        };
        let root = cx.create(NodeData::Scroll {
            axis: ScrollAxis::Vertical,
            scrollbar,
        });
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(160.0);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let top = cx.create_child(root, NodeData::Div);
        for _ in 0..self.pool {
            let row = cx.create_child(root, NodeData::Div);
            let label = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::from(""),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let mut label_visual = VisualStyle::default();
            label_visual.pointer_events = PointerEvents::None;
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(label, LayoutStyle::default());
            cx.set_visual(label, label_visual);
            self.rows.push(VirtualRow { row, label });
        }
        let bottom = cx.create_child(root, NodeData::Div);
        self.root = root;
        self.top = top;
        self.bottom = bottom;
        self.rebind(cx, 0);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.index_of(event.target),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_window(cx);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Scroll { target, offset, .. } => {
                if *target != cx.widget_id() {
                    return false;
                }
                let first = (*offset / self.row_height).floor().max(0.0) as usize;
                if first != self.window.start {
                    self.rebind(cx, first);
                }
                true
            }
            RawCommand::Click { key: Some(key), .. } => {
                let Some(index) = self.index_of(*key) else {
                    return false;
                };
                self.selected = Some(index);
                self.apply_window(cx);
                cx.notify_parent(VirtualListAction::Selected(index));
                true
            }
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_window(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<VirtualListMsg>() else {
            return false;
        };
        match msg {
            VirtualListMsg::Items(items) => {
                self.items = items.clone();
                self.selected = self.selected.filter(|index| *index < self.items.len());
                self.rebind(cx, self.window.start);
            }
            VirtualListMsg::Item(index, text) => {
                if let Some(slot) = self.items.get_mut(*index) {
                    *slot = Arc::clone(text);
                    if let Some(offset) = index.checked_sub(self.window.start)
                        && let Some(row) = self.rows.get(offset)
                    {
                        cx.set_text(row.label, Arc::clone(text));
                    }
                }
            }
            VirtualListMsg::Select(index) => {
                self.selected = index.filter(|index| *index < self.items.len());
                self.apply_window(cx);
            }
        }
        true
    }
}
