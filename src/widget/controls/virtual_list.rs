//! 虚拟列表：只挂载可见行，滚动时复用行节点并重绑数据。
//!
//! 行池与窗口是实例的私有事实，但句柄与实例共用同一份状态（`Rc<RefCell>`），
//! 所以 `set_items` / `select` 可以直接重绑窗口，不需要消息通道。

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData, PointerEvents,
    RawCommand, ScrollAxis, ScrollbarDecl, ScrollbarVisibility, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::Edges;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken, UiTheme,
};

const OVERSCAN: usize = 2;

/// 虚拟列表向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualListAction {
    /// 点击了某个逻辑下标。
    Selected(usize),
}

/// 行池与窗口状态：句柄与实例共用一份。
#[derive(Debug)]
pub(crate) struct VirtualState {
    items: Vec<Arc<str>>,
    row_height: f64,
    pool: usize,
    selected: Option<usize>,
    hovered: Option<usize>,
    window: Range<usize>,
}

/// 节点零件：根、上下占位块与固定行池。
#[derive(Debug, Clone)]
pub(crate) struct VirtualParts {
    top: Element,
    bottom: Element,
    rows: Vec<(Element, Element)>,
}

/// 虚拟列表值句柄。
#[derive(Debug, Clone)]
pub struct VirtualList {
    id: crate::dom::WidgetId,
    /// 根节点（`ScrollView`）。
    pub root: Element,
    parts: VirtualParts,
    state: Rc<RefCell<VirtualState>>,
}

super::util::impl_widget_handle!(VirtualList);

pub(crate) struct VirtualListWidget {
    parts: VirtualParts,
    state: Rc<RefCell<VirtualState>>,
}

impl VirtualList {
    /// 在父节点下建一个虚拟列表。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], row_height: f64, height: f64) -> Self {
        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let row_height = row_height.max(1.0);
        let pool = ((height.max(row_height) / row_height).ceil() as usize).max(1) + OVERSCAN;
        let state = Rc::new(RefCell::new(VirtualState {
            items,
            row_height,
            pool,
            selected: None,
            hovered: None,
            window: 0..0,
        }));
        let handle = cx.mount_control(parent, VirtualListWidget::new(Rc::clone(&state)));
        let root = handle.root;
        let children = cx.node(root).expect("虚拟列表根节点存在").child_nodes().to_vec();
        let mut rows = Vec::new();
        for row in &children[1..children.len() - 1] {
            if let Some(label) = cx.node(*row).and_then(|node| node.child_nodes().first().copied()) {
                rows.push((*row, label));
            }
        }
        let parts = VirtualParts {
            top: children[0],
            bottom: children[children.len() - 1],
            rows,
        };
        Self::rebind(cx, &parts, &state, 0);
        Self {
            id: handle.id,
            root,
            parts,
            state,
        }
    }

    /// 总行数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.state.borrow().items.len()
    }

    /// 是否没有数据。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.state.borrow().items.is_empty()
    }

    /// 行池槽位（固定节点，测试 / 诊断用）。
    #[must_use]
    pub fn row_slot(&self, slot: usize) -> Option<Element> {
        self.parts.rows.get(slot).map(|(row, _)| *row)
    }

    /// 行池大小。
    #[must_use]
    pub fn pool_len(&self) -> usize {
        self.parts.rows.len()
    }

    /// 替换数据并重绑当前窗口。
    pub fn set_items(&self, cx: &mut Ctx<'_>, items: &[&str]) {
        let first = {
            let mut state = self.state.borrow_mut();
            state.items = items.iter().map(|item| Arc::from(*item)).collect();
            let total = state.items.len();
            state.selected = state.selected.filter(|index| *index < total);
            state.window.start
        };
        Self::rebind(cx, &self.parts, &self.state, first);
    }

    /// 更新单项文本；不在当前窗口时只改数据。
    pub fn set_item(&self, cx: &mut Ctx<'_>, index: usize, text: &str) {
        let visible = {
            let mut state = self.state.borrow_mut();
            let Some(slot) = state.items.get_mut(index) else {
                return;
            };
            *slot = Arc::from(text);
            index
                .checked_sub(state.window.start)
                .filter(|offset| *offset < state.window.len())
        };
        if let Some(offset) = visible
            && let Some((_, label)) = self.parts.rows.get(offset)
        {
            cx.set_text(*label, text);
        }
    }

    /// 选中某一逻辑下标（`None` 清空）。
    pub fn select(&self, cx: &mut Ctx<'_>, index: Option<usize>) {
        {
            let mut state = self.state.borrow_mut();
            let total = state.items.len();
            state.selected = index.filter(|index| *index < total);
        }
        Self::apply_window(cx, &self.parts, &self.state);
    }

    fn rebind(cx: &mut Ctx<'_>, parts: &VirtualParts, state: &Rc<RefCell<VirtualState>>, first: usize) {
        let (row_height, total, pool) = {
            let state = state.borrow();
            (state.row_height, state.items.len(), parts.rows.len())
        };
        let first = first.min(total.saturating_sub(pool));
        let end = (first + pool).min(total);
        {
            let mut state = state.borrow_mut();
            state.window = first..end;
            let items = state.items.clone();
            for (slot, (_, label)) in parts.rows.iter().enumerate() {
                let index = first + slot;
                if index < total {
                    cx.set_text(*label, Arc::clone(&items[index]));
                }
            }
        }
        cx.edit_layout(parts.top, |layout| {
            layout.height = Length::px(first as f64 * row_height)
        });
        cx.edit_layout(parts.bottom, |layout| {
            layout.height = Length::px((total - end) as f64 * row_height);
        });
        Self::apply_window(cx, parts, state);
    }

    fn apply_window(cx: &mut Ctx<'_>, parts: &VirtualParts, state: &Rc<RefCell<VirtualState>>) {
        let theme = cx.theme_shared();
        let state = state.borrow();
        let total = state.items.len();
        for (slot, (row, _)) in parts.rows.iter().enumerate() {
            let index = state.window.start + slot;
            let (layout, visual) = row_parts(&theme, &state, index, index < total);
            cx.edit_layout(*row, |slot| *slot = layout);
            cx.edit_visual(*row, |slot| *slot = visual);
        }
    }
}

fn row_parts(theme: &UiTheme, state: &VirtualState, index: usize, mounted: bool) -> (LayoutStyle, VisualStyle) {
    let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    if !mounted {
        layout.display = Display::None;
        return (layout, visual);
    }
    layout.direction = FlexDirection::Row;
    layout.align_items = AlignItems::Center;
    layout.height = Length::px(state.row_height);
    layout.padding = Edges::new(0.0, padding, 0.0, padding);
    if index + 1 < state.items.len() {
        layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
        visual.border_color = theme.border(BorderToken::Level1);
    }
    visual.cursor = Cursor::Pointer;
    if state.selected == Some(index) {
        visual.background = theme.brand(Shade::Light);
        visual.color = theme.text(TextToken::Brand);
    } else {
        visual.color = theme.text(TextToken::Primary);
        if state.hovered == Some(index) {
            visual.background = theme.bg(BgToken::ContainerHover);
        }
    }
    (layout, visual)
}

impl VirtualParts {
    fn index_of(&self, state: &VirtualState, node: Element) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(slot, (row, label))| (*row == node || *label == node).then_some(state.window.start + slot))
    }
}

impl VirtualListWidget {
    fn new(state: Rc<RefCell<VirtualState>>) -> Self {
        Self {
            parts: VirtualParts {
                top: Element::default(),
                bottom: Element::default(),
                rows: Vec::new(),
            },
            state,
        }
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
        let background = theme.bg(BgToken::SpecialComponent);
        cx.edit_layout(root, |layout| {
            layout.width = Length::px(240.0);
            layout.height = Length::px(160.0);
        });
        cx.edit_visual(root, |visual| visual.background = background);

        let top = cx.create_child(root, NodeData::Div);
        let pool = self.state.borrow().pool;
        let mut rows = Vec::with_capacity(pool);
        for _ in 0..pool {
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
            rows.push((row, label));
        }
        let bottom = cx.create_child(root, NodeData::Div);
        self.parts = VirtualParts { top, bottom, rows };
        VirtualList::rebind(cx, &self.parts, &self.state, 0);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                let state = self.state.borrow();
                let index = self.parts.index_of(&state, event.target);
                drop(state);
                index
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
            VirtualList::apply_window(cx, &self.parts, &self.state);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Scroll { target, offset, .. } => {
                if *target != cx.widget_id() {
                    return false;
                }
                let (row_height, start) = {
                    let state = self.state.borrow();
                    (state.row_height, state.window.start)
                };
                let first = (*offset / row_height).floor().max(0.0) as usize;
                if first != start {
                    VirtualList::rebind(cx, &self.parts, &self.state, first);
                }
                true
            }
            RawCommand::Click { key: Some(key), .. } => {
                let index = {
                    let state = self.state.borrow();
                    self.parts.index_of(&state, *key)
                };
                let Some(index) = index else {
                    return false;
                };
                self.state.borrow_mut().selected = Some(index);
                VirtualList::apply_window(cx, &self.parts, &self.state);
                cx.notify_parent(VirtualListAction::Selected(index));
                true
            }
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        VirtualList::apply_window(cx, &self.parts, &self.state);
    }
}
