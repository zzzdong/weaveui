//! 虚拟列表：只挂载可见行，滚动时复用行节点并重绑数据。
//!
//! 与普通 `List` 的区别：`List` 为每一项建一行，行数是 DOM 节点数；虚拟列表只建
//! 「可见行 + 缓冲」这么多行，行节点在滚动时换绑逻辑下标。
//!
//! 位置由两个占位块撑起：`top` 的高度 = `首个可见行 × 行高`，`bottom` 补足剩余，
//! 因此内容总高恒为 `行数 × 行高`，滚动范围与滚动条不需要额外维护。
//!
//! 滚动偏移的唯一真相是 `ScrollState`；`ScrollView` 在偏移变化时上报
//! `RawCommand::Scroll`（滚轮 / 拖拽 / 惯性都算），本控件据此重绑窗口。

use std::ops::Range;
use std::sync::Arc;

use super::ctx::Ctx;
use super::theme::{BgToken, BorderToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData, PointerEvents,
    RawCommand, ScrollAxis, ScrollbarDecl, ScrollbarVisibility, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::Edges;

/// 可见区域之外多挂的行数：滚动时先有内容再布局，避免边缘露白。
const OVERSCAN: usize = 2;

/// 虚拟列表句柄。
pub struct VirtualList {
    /// 根节点（`ScrollView`）。
    pub root: Element,
    /// 顶部占位块：高度 = 首个可见行 × 行高。
    top: Element,
    /// 底部占位块：补足剩余内容高度。
    bottom: Element,
    /// 行池：节点数固定，逻辑下标随窗口移动。
    rows: Vec<VirtualRow>,
    /// 数据（只读共享，行重绑时克隆句柄）。
    items: Vec<Arc<str>>,
    /// 固定行高。
    row_height: f64,
    /// 当前选中的逻辑下标。
    selected: Option<usize>,
    /// 当前悬停的逻辑下标。
    hovered: Option<usize>,
    /// 池当前绑定的逻辑区间。
    window: Range<usize>,
}

struct VirtualRow {
    row: Element,
    label: Element,
}

impl VirtualList {
    /// 在父节点下建一个虚拟列表。
    ///
    /// `height` 是视口高度；行池大小由 `height / row_height` 决定（再加 `OVERSCAN`）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], row_height: f64, height: f64) -> Self {
        let theme = cx.theme_shared();
        let row_height = row_height.max(1.0);
        let scrollbar = ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: ScrollbarVisibility::Auto,
        };
        let root = cx.create_child(
            parent,
            NodeData::Scroll {
                axis: ScrollAxis::Vertical,
                scrollbar,
            },
        );
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(height.max(row_height));
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let top = cx.create_child(root, NodeData::Div);
        let pool = ((height.max(row_height) / row_height).ceil() as usize).max(1) + OVERSCAN;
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
            let label_layout = LayoutStyle::default();
            let mut label_visual = VisualStyle::default();
            label_visual.pointer_events = PointerEvents::None;
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(label, label_layout);
            cx.set_visual(label, label_visual);
            rows.push(VirtualRow { row, label });
        }
        let bottom = cx.create_child(root, NodeData::Div);

        let mut list = Self {
            root,
            top,
            bottom,
            rows,
            items: items.iter().map(|item| Arc::from(*item)).collect(),
            row_height,
            selected: None,
            hovered: None,
            window: 0..0,
        };
        list.rebind(cx, 0);
        list
    }

    /// 当前窗口（逻辑下标区间）。
    #[must_use]
    pub fn visible_range(&self) -> Range<usize> {
        self.window.clone()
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

    /// 当前选中项。
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 命中哪一行（命中行内文字时也算该行），返回**逻辑下标**。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(slot, row)| (row.row == node || row.label == node).then_some(self.window.start + slot))
    }

    /// 某一逻辑下标当前是否挂在池里。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        let offset = index.checked_sub(self.window.start)?;
        self.rows.get(offset).map(|row| row.row)
    }

    /// 替换数据并重绑当前窗口。
    pub fn set_items(&mut self, cx: &mut Ctx<'_>, items: &[&str]) {
        self.items = items.iter().map(|item| Arc::from(*item)).collect();
        self.selected = self.selected.filter(|index| *index < self.items.len());
        self.rebind(cx, self.window.start);
    }

    /// 更新单项文本；不在当前窗口时只改数据，滚动到该行时自然生效。
    pub fn set_item(&mut self, cx: &mut Ctx<'_>, index: usize, text: &str) {
        let Some(slot) = self.items.get_mut(index) else {
            return;
        };
        *slot = Arc::from(text);
        if let Some(offset) = index.checked_sub(self.window.start)
            && let Some(row) = self.rows.get(offset)
        {
            cx.set_text(row.label, text);
        }
    }

    /// 选中某一逻辑下标（`None` 清空）。
    pub fn select(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        self.selected = index.filter(|index| *index < self.items.len());
        self.apply_window(cx);
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                let next = self.index_of(event.target);
                if next != self.hovered {
                    self.hovered = next;
                    self.apply_window(cx);
                }
                if next.is_some() {
                    EventFlow::Handled
                } else {
                    EventFlow::Pass
                }
            }
            UiEventKind::PointerLeave { .. } => {
                if self.hovered.take().is_some() {
                    self.apply_window(cx);
                }
                EventFlow::Handled
            }
            _ => EventFlow::Pass,
        }
    }

    /// 处理滚动命令：偏移变化即重绑窗口。
    pub fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Scroll { target, offset, .. } = command else {
            return false;
        };
        if *target != cx.widget_id() {
            return false;
        }
        let first = (*offset / self.row_height).floor().max(0.0) as usize;
        if first != self.window.start {
            self.rebind(cx, first);
        }
        true
    }

    /// 从当前主题重建行样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_window(cx);
    }

    /// 把窗口重绑到 `first` 起点：调整占位块、改行文本与样式。
    fn rebind(&mut self, cx: &mut Ctx<'_>, first: usize) {
        let total = self.items.len();
        let pool = self.rows.len();
        let first = first.min(total.saturating_sub(pool));
        self.window = first..(first + pool).min(total);

        let top = first as f64 * self.row_height;
        let bottom = (total - self.window.end) as f64 * self.row_height;
        cx.set_layout(
            self.top,
            LayoutStyle {
                height: Length::px(top),
                ..LayoutStyle::default()
            },
        );
        cx.set_layout(
            self.bottom,
            LayoutStyle {
                height: Length::px(bottom),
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

    /// 只重写窗口内行节点的样式（选中 / 悬停 / 分隔线 / 隐藏空槽）。
    fn apply_window(&self, cx: &mut Ctx<'_>) {
        let total = self.items.len();
        for (slot, row) in self.rows.iter().enumerate() {
            let index = self.window.start + slot;
            let (layout, visual) = self.row_parts(cx, index, index < total);
            cx.set_layout(row.row, layout);
            cx.set_visual(row.row, visual);
        }
    }

    /// 一行的布局与视觉属性。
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
}
