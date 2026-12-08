//! `pagination` 控件：TDesign 风格页码分页器（当前页实心品牌底 + 反色字）。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length,
    NodeData, PointerEvents, Style, TextAlign, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, usize_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BorderToken, FontToken, RadiusToken, Shade, TextToken, UiTheme};

/// 最多同时显示几个页码槽位；超出时用 `…` 代替中间页。
const MAX_PAGES: usize = 7;

/// 省略号占位文本。
const ELLIPSIS: &str = "…";

/// 分页状态：当前页、总页数、悬停按钮。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PageState {
    page: usize,
    total: usize,
    hovered: Option<Element>,
}

/// 分页值句柄。
#[derive(Debug, Clone)]
pub struct Pagination {
    /// 根节点。
    pub root: Element,
    prev: Element,
    next: Element,
    pages: Vec<Element>,
    labels: Vec<Element>,
    state: Rc<Cell<PageState>>,
}

super::util::impl_widget_handle!(Pagination);

pub(crate) struct PaginationWidget {
    root: Element,
    prev: Element,
    next: Element,
    pages: Vec<Element>,
    labels: Vec<Element>,
    state: Rc<Cell<PageState>>,
}

impl Pagination {
    /// 从 XML 属性创建分页器。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let total = usize_attr(attrs, "total", 1).max(1);
        let page = usize_attr(attrs, "page", 1).max(1);
        let p = Self::build(cx, parent, total);
        p.set_page(cx, page);
        p
    }

    /// 在父节点下建一个分页器（`total` 至少为 1）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, total: usize) -> Self {
        let total = total.max(1);
        let state = Rc::new(Cell::new(PageState {
            page: 1,
            total,
            hovered: None,
        }));
        let handle = cx.mount_control(parent, PaginationWidget::new(Rc::clone(&state)));
        let root = handle.root;
        let children = cx.node(root).expect("分页根节点存在").child_nodes().to_vec();
        let prev = children[0];
        let next = children[children.len() - 1];
        let mut pages = Vec::new();
        for button in &children[1..children.len() - 1] {
            if cx.node(*button).is_some_and(|node| !node.child_nodes().is_empty()) {
                pages.push(*button);
            }
        }
        let labels: Vec<Element> = pages
            .iter()
            .map(|button| cx.node(*button).expect("页码按钮存在").child_nodes()[0])
            .collect();
        let state_value = state.get();
        PaginationWidget::render(cx, &prev, &next, &pages, &labels, state_value);
        Self {
            root,
            prev,
            next,
            pages,
            labels,
            state,
        }
    }

    /// 上一页按钮（宿主用它认领点击）。
    #[must_use]
    pub const fn prev_root(&self) -> Element {
        self.prev
    }

    /// 下一页按钮（宿主用它认领点击）。
    #[must_use]
    pub const fn next_root(&self) -> Element {
        self.next
    }

    /// 某个可见页码的按钮节点（宿主用它认领点击）。
    #[must_use]
    pub fn page_root(&self, page: usize, current: usize) -> Option<Element> {
        let slot = window(current, self.state.get().total)
            .iter()
            .position(|value| *value == Some(page))?;
        self.pages.get(slot).copied()
    }

    /// 命中的是哪一个页码按钮（省略号 / 隐藏槽位不算）。
    ///
    /// 左右箭头也在这里映射成目标页：上一页 `current - 1`、下一页 `current + 1`；
    /// 已经在边界时返回 `None`（箭头禁用，不产生动作）。
    #[must_use]
    pub fn index_of(&self, node: Element, current: usize) -> Option<usize> {
        let state = self.state.get();
        if node == self.prev {
            return (current > 1).then_some(current - 1);
        }
        if node == self.next {
            return (current < state.total).then_some(current + 1);
        }
        let window = window(current, state.total);
        self.pages
            .iter()
            .position(|button| *button == node)
            .and_then(|slot| window.get(slot).copied().flatten())
    }

    /// 翻到指定页，越界夹到 `1..=total`。
    pub fn set_page(&self, cx: &mut Ctx<'_>, page: usize) {
        let mut state = self.state.get();
        state.page = page.clamp(1, state.total);
        self.state.set(state);
        PaginationWidget::render(cx, &self.prev, &self.next, &self.pages, &self.labels, state);
    }
}

/// 当前页附近的页码槽位；`None` 表示省略号。
///
/// 总页数不超过槽位数时全部显示；否则首尾页固定，按当前位置在首段 / 中段 / 末段
/// 选一种 7 槽布局（`1 2 3 4 5 … 100` / `1 … 49 50 51 … 100` / `1 … 96 97 98 99 100`）。
fn window(page: usize, total: usize) -> Vec<Option<usize>> {
    let total = total.max(1);
    let page = page.clamp(1, total);
    if total <= MAX_PAGES {
        return (1..=total).map(Some).collect();
    }
    if page <= 4 {
        vec![Some(1), Some(2), Some(3), Some(4), Some(5), None, Some(total)]
    } else if page + 3 >= total {
        vec![
            Some(1),
            None,
            Some(total - 4),
            Some(total - 3),
            Some(total - 2),
            Some(total - 1),
            Some(total),
        ]
    } else {
        vec![
            Some(1),
            None,
            Some(page - 1),
            Some(page),
            Some(page + 1),
            None,
            Some(total),
        ]
    }
}

impl PaginationWidget {
    fn new(state: Rc<Cell<PageState>>) -> Self {
        Self {
            root: Element::default(),
            prev: Element::default(),
            next: Element::default(),
            pages: Vec::new(),
            labels: Vec::new(),
            state,
        }
    }

    fn render(
        cx: &mut Ctx<'_>,
        prev: &Element,
        next: &Element,
        pages: &[Element],
        labels: &[Element],
        state: PageState,
    ) {
        let window = window(state.page, state.total);
        let theme = cx.theme_shared();
        let prev_disabled = state.page <= 1;
        let next_disabled = state.page >= state.total;
        let parts = arrow_style(&theme, state.hovered == Some(*prev) && !prev_disabled, prev_disabled);
        cx.edit_layout(*prev, |layout| *layout = parts.layout);
        cx.edit_visual(*prev, |visual| *visual = parts.visual);
        let parts = arrow_style(&theme, state.hovered == Some(*next) && !next_disabled, next_disabled);
        cx.edit_layout(*next, |layout| *layout = parts.layout);
        cx.edit_visual(*next, |visual| *visual = parts.visual);
        for (slot, button) in pages.iter().enumerate() {
            match window.get(slot).copied() {
                None => {
                    cx.edit_layout(*button, |layout| layout.display = Display::None);
                }
                Some(None) => {
                    if let Some(label) = labels.get(slot) {
                        cx.set_text(*label, ELLIPSIS);
                    }
                    let parts = ellipsis_style(&theme);
                    cx.edit_layout(*button, |layout| *layout = parts.layout);
                    cx.edit_visual(*button, |visual| *visual = parts.visual);
                }
                Some(Some(page)) => {
                    let active = page == state.page;
                    if let Some(label) = labels.get(slot) {
                        cx.set_text(*label, page.to_string());
                    }
                    let parts = page_style(&theme, state.hovered == Some(*button) && !active, active);
                    cx.edit_layout(*button, |layout| *layout = parts.layout);
                    cx.edit_visual(*button, |visual| *visual = parts.visual);
                }
            }
        }
    }
}

impl Widget for PaginationWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(6.0, 0.0);
        cx.set_layout(root, layout);

        let prev = arrow(cx, root, Icon::ChevronLeft);
        let mut pages = Vec::with_capacity(MAX_PAGES);
        let mut labels = Vec::with_capacity(MAX_PAGES);
        for _ in 0..MAX_PAGES {
            let button = cx.create_child(root, NodeData::Div);
            let label = cx.create_child(
                button,
                NodeData::Text {
                    content: Arc::from(""),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let mut label_visual = VisualStyle::default();
            label_visual.pointer_events = PointerEvents::None;
            label_visual.text_align = TextAlign::Center;
            // 页码文字跟随按钮颜色（当前页反色、禁用灰）。
            label_visual.inherit_color = true;
            cx.set_layout(label, LayoutStyle::default());
            cx.set_visual(label, label_visual);
            pages.push(button);
            labels.push(label);
        }
        let next = arrow(cx, root, Icon::ChevronRight);
        self.root = root;
        self.prev = prev;
        self.next = next;
        self.pages = pages;
        self.labels = labels;
        let state = self.state.get();
        Self::render(cx, &prev, &next, &self.pages, &self.labels, state);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let state = self.state.get();
        let candidate = match &event.kind {
            UiEventKind::PointerEnter { .. } if event.target == self.prev => (state.page > 1).then_some(self.prev),
            UiEventKind::PointerEnter { .. } if event.target == self.next => {
                (state.page < state.total).then_some(self.next)
            }
            UiEventKind::PointerEnter { .. } => self
                .pages
                .iter()
                .position(|button| *button == event.target)
                .filter(|slot| window(state.page, state.total).get(*slot).is_some_and(Option::is_some))
                .map(|slot| self.pages[slot]),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if candidate != state.hovered {
            let mut state = state;
            state.hovered = candidate;
            self.state.set(state);
            Self::render(cx, &self.prev, &self.next, &self.pages, &self.labels, state);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let state = self.state.get();
        Self::render(cx, &self.prev, &self.next, &self.pages, &self.labels, state);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Pagination {
    fn kind(&self) -> &'static str {
        "<Pagination>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        let page = if value.is_finite() {
            value.max(0.0).round() as usize
        } else {
            0
        };
        self.set_page(cx, page.max(1));
    }
    fn index_of(&self, node: Element) -> Option<usize> {
        let state = self.state.get();
        Pagination::index_of(self, node, state.page)
    }
    fn row_node(&self, index: usize) -> Option<Element> {
        let state = self.state.get();
        Pagination::page_root(self, index, state.page)
    }
    fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        match index {
            Some(i) => self.set_page(cx, i.max(1)),
            None => panic!("<Pagination> 没有空选中状态，`choose` 需要具体下标"),
        }
    }
    fn selected_index(&self) -> Option<usize> {
        let state = self.state.get();
        Some(state.page)
    }
}

fn arrow(cx: &mut Ctx<'_>, parent: Element, icon: Icon) -> Element {
    let root = cx.create_child(parent, NodeData::Div);
    let glyph = cx.create_child(root, NodeData::Icon { icon, size: 16.0 });
    let mut visual = VisualStyle::default();
    visual.pointer_events = PointerEvents::None;
    cx.set_layout(glyph, LayoutStyle::default());
    cx.set_visual(glyph, visual);
    root
}

fn arrow_style(theme: &UiTheme, hovered: bool, disabled: bool) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.width = Length::px(28.0);
    layout.height = Length::px(28.0);
    layout.align_items = AlignItems::Center;
    layout.justify_content = JustifyContent::Center;
    layout.border = Edges::all(1.0);
    visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
    visual.cursor = if disabled { Cursor::NotAllowed } else { Cursor::Pointer };
    visual.background = Color::TRANSPARENT;
    visual.border_color = theme.border(BorderToken::Level2);
    visual.color = if disabled {
        theme.text(TextToken::Disabled)
    } else if hovered {
        visual.border_color = theme.brand(Shade::Hover);
        theme.brand(Shade::Hover)
    } else {
        theme.text(TextToken::Secondary)
    };
    Style { layout, visual }
}

fn page_style(theme: &UiTheme, hovered: bool, active: bool) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.width = Length::px(28.0);
    layout.height = Length::px(28.0);
    layout.align_items = AlignItems::Center;
    layout.justify_content = JustifyContent::Center;
    layout.border = Edges::all(1.0);
    visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
    visual.cursor = Cursor::Pointer;
    if active {
        visual.background = theme.brand(Shade::Base);
        visual.border_color = theme.brand(Shade::Base);
        visual.color = theme.text(TextToken::Anti);
    } else {
        visual.background = Color::TRANSPARENT;
        visual.border_color = theme.border(BorderToken::Level2);
        visual.color = theme.text(TextToken::Secondary);
        if hovered {
            visual.border_color = theme.brand(Shade::Hover);
            visual.color = theme.brand(Shade::Hover);
        }
    }
    Style { layout, visual }
}

/// 省略号不是按钮：无边框、不参与命中，只占一个页码宽度。
fn ellipsis_style(theme: &UiTheme) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.width = Length::px(28.0);
    layout.height = Length::px(28.0);
    layout.align_items = AlignItems::Center;
    layout.justify_content = JustifyContent::Center;
    visual.color = theme.text(TextToken::Secondary);
    visual.cursor = Cursor::Default;
    visual.pointer_events = PointerEvents::None;
    Style { layout, visual }
}
