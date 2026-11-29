//! `pagination` 控件：TDesign 风格页码分页器（当前页实心品牌底 + 反色字）。

use std::sync::Arc;

use super::ctx::Ctx;
use super::theme::{BorderToken, FontToken, RadiusToken, Shade, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length, NodeData,
    PointerEvents, Style, TextAlign, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges, Size};

/// 最多同时显示几个页码；超出用滑动窗口。
const MAX_PAGES: usize = 7;

/// 分页句柄。
pub struct Pagination {
    /// 根节点。
    pub root: Element,
    prev: Element,
    next: Element,
    pages: Vec<Element>,
    labels: Vec<Element>,
    page: usize,
    total: usize,
    hovered: Option<Element>,
}

impl Pagination {
    /// 在父节点下建一个分页器（`total` 至少为 1）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, total: usize) -> Self {
        let theme = cx.theme_shared();
        let total = total.max(1);
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(6.0, 0.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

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
            let label_layout = LayoutStyle::default();
            let mut label_visual = VisualStyle::default();
            label_visual.pointer_events = PointerEvents::None;
            label_visual.text_align = TextAlign::Center;
            cx.set_layout(label, label_layout);
            cx.set_visual(label, label_visual.clone());
            pages.push(button);
            labels.push(label);
        }
        let next = arrow(cx, root, Icon::ChevronRight);
        let pagination = Self {
            root,
            prev,
            next,
            pages,
            labels,
            page: 1,
            total,
            hovered: None,
        };
        pagination.apply(cx);
        pagination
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
    pub fn page_root(&self, page: usize) -> Option<Element> {
        let slot = self.window().iter().position(|value| *value == page)?;
        self.pages.get(slot).copied()
    }

    /// 命中的是哪一个页码按钮（隐藏的槽位不算）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        let window = self.window();
        self.pages
            .iter()
            .position(|button| *button == node)
            .and_then(|slot| window.get(slot).copied())
    }

    /// 当前页（1 基）。
    #[must_use]
    pub const fn page(&self) -> usize {
        self.page
    }

    /// 总页数。
    #[must_use]
    pub const fn total(&self) -> usize {
        self.total
    }

    /// 翻到指定页，越界夹到 `1..=total`。
    pub fn set_page(&mut self, cx: &mut Ctx<'_>, page: usize) {
        self.page = page.clamp(1, self.total);
        self.apply(cx);
    }

    /// 指针悬停：当前页不响应 hover 变化。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let candidate = match &event.kind {
            UiEventKind::PointerEnter { .. } if event.target == self.prev => Some(self.prev),
            UiEventKind::PointerEnter { .. } if event.target == self.next => Some(self.next),
            UiEventKind::PointerEnter { .. } => self.index_of(event.target).and_then(|page| self.page_root(page)),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if candidate == self.hovered {
            return if candidate.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = candidate;
        self.apply(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建样式。
    pub fn sync(&self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn window(&self) -> Vec<usize> {
        if self.total <= MAX_PAGES {
            return (1..=self.total).collect();
        }
        let start = self.page.saturating_sub(3).clamp(1, self.total - MAX_PAGES + 1);
        (start..start + MAX_PAGES).collect()
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let window = self.window();
        let theme = cx.theme_shared();
        {
            let parts = button_style(&theme, self.hovered == Some(self.prev), false);
            cx.set_layout(self.prev, parts.layout);
            cx.set_visual(self.prev, parts.visual);
        }
        {
            let parts = button_style(&theme, self.hovered == Some(self.next), false);
            cx.set_layout(self.next, parts.layout);
            cx.set_visual(self.next, parts.visual);
        }
        for (slot, button) in self.pages.iter().enumerate() {
            if let Some(page) = window.get(slot) {
                let active = *page == self.page;
                cx.set_text(self.labels[slot], page.to_string());
                let parts = button_style(&theme, self.hovered == Some(*button) && !active, active);
                cx.set_layout(*button, parts.layout);
                cx.set_visual(*button, parts.visual);
            } else {
                let mut hidden = Style::default();
                hidden.layout.display = Display::None;
                {
                    let parts = hidden;
                    cx.set_layout(*button, parts.layout);
                    cx.set_visual(*button, parts.visual);
                }
            }
        }
    }
}

/// 箭头按钮：与页码按钮共用同一套视觉规范。
fn arrow(cx: &mut Ctx<'_>, parent: Element, icon: Icon) -> Element {
    let root = cx.create_child(parent, NodeData::Div);
    let glyph = cx.create_child(root, NodeData::Icon { icon, size: 16.0 });
    let layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    visual.pointer_events = PointerEvents::None;
    cx.set_layout(glyph, layout);
    cx.set_visual(glyph, visual.clone());
    root
}

/// TDesign：常规字 Secondary；hover 字与边都变品牌 hover；当前页实心品牌底 + 反色字。
fn button_style(theme: &super::theme::UiTheme, hovered: bool, active: bool) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.width = Length::px(28.0);
    layout.height = Length::px(28.0);
    layout.align_items = AlignItems::Center;
    layout.justify_content = JustifyContent::Center;
    layout.border = Edges::all(1.0);
    visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
    visual.cursor = crate::dom::Cursor::Pointer;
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
