//! `select` 控件。

use super::ctx::{Ctx, OverlayHandle};
use super::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length,
    NodeData, OverlaySpec, PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges};
use std::sync::Arc;

/// 选择器：收起时显示当前项，点开后用锚定浮层选择新值。
pub struct Select {
    /// 触发器根节点。
    pub root: Element,
    label: Element,
    arrow: Element,
    items: Vec<Arc<str>>,
    selected: Option<usize>,
    open: Option<MenuItemOverlay>,
    width: f64,
    hovered: Option<Element>,
}

struct MenuItemOverlay {
    handle: OverlayHandle,
    rows: Vec<Element>,
}

impl Select {
    /// 在父节点下建一个选择器（`selected` 越界落到最后一项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, items: &[&str], selected: Option<usize>) -> Self {
        let theme = cx.theme_shared();
        let width = 180.0;

        let root = cx.create_child(parent, NodeData::Div);

        let items: Vec<Arc<str>> = items.iter().map(|item| Arc::from(*item)).collect();
        let selected = selected.filter(|index| *index < items.len());
        let control_height = theme.px(SizeToken::Comp(ControlHeight::M));
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: selected.map_or_else(|| Arc::from("请选择"), |index| Arc::clone(&items[index])),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        // 与 Button 的文案一致：行盒由 align-items 居中，cap 盒再对齐行盒中心。
        let label_layout = LayoutStyle::default();
        let mut label_visual = VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        cx.set_layout(label, label_layout);
        cx.set_visual(label, label_visual.clone());

        let icon_size = theme.font(FontToken::BodyMedium).size;
        let arrow = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::ChevronDown,
                size: icon_size,
            },
        );
        let mut arrow_layout = LayoutStyle::default();
        arrow_layout.width = Length::px(icon_size);
        arrow_layout.height = Length::px(control_height);
        let mut arrow_visual = VisualStyle::default();
        arrow_visual.color = theme.text(TextToken::Secondary);
        arrow_visual.pointer_events = PointerEvents::None;
        cx.set_layout(arrow, arrow_layout);
        cx.set_visual(arrow, arrow_visual.clone());

        let select = Self {
            root,
            label,
            arrow,
            items,
            selected,
            open: None,
            width,
            hovered: None,
        };
        select.apply_trigger(cx);
        select
    }

    /// 当前选中的下标。
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 当前选中文案。
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        self.selected.and_then(|index| self.items.get(index)).map(AsRef::as_ref)
    }

    /// 设置触发器宽度；同步与展开浮层都沿用这个值，不会被 `sync` 覆盖。
    pub fn set_width(&mut self, cx: &mut Ctx<'_>, width: f64) {
        self.width = width;
        self.apply_trigger(cx);
    }

    /// 链式设置触发器宽度。
    pub fn with_width(mut self, cx: &mut Ctx<'_>, width: f64) -> Self {
        self.set_width(cx, width);
        self
    }

    /// 是否展开。
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// 点中的是触发器。
    #[must_use]
    pub fn is_trigger(&self, node: Element) -> bool {
        self.root == node
    }

    /// 点中的是展开后的第几项。
    #[must_use]
    pub fn option_at(&self, node: Element) -> Option<usize> {
        let menu = self.open.as_ref()?;
        menu.rows.iter().position(|row| *row == node)
    }

    /// 展开后的选项行（锚定 / 测试用）。
    #[must_use]
    pub fn option_root(&self, index: usize) -> Option<Element> {
        self.open.as_ref()?.rows.get(index).copied()
    }

    /// 当前浮层的关闭身份（`OverlayDismiss.key`）。
    #[must_use]
    pub fn overlay_key(&self) -> Option<Element> {
        self.open.as_ref().map(|menu| menu.handle.key)
    }

    /// 展开 / 收起。
    pub fn toggle(&mut self, cx: &mut Ctx<'_>) {
        if self.open.is_some() {
            self.close(cx);
        } else {
            self.open(cx);
        }
    }

    /// 展开菜单：锚到触发器，选项行是真实节点。
    pub fn open(&mut self, cx: &mut Ctx<'_>) {
        if self.open.is_some() || self.items.is_empty() {
            return;
        }
        let theme = cx.theme_shared();
        let anchor = self.root;
        // TDesign 的下拉面板与输入框同宽；用当前几何而不是构造时的默认值。
        let width = cx
            .bounds(anchor)
            .map(|rect| rect.width())
            .filter(|value| *value > 0.0)
            .unwrap_or(self.width);
        let handle = cx.open_overlay(
            OverlaySpec::anchored(anchor)
                .gap(4.0)
                .fit_content()
                .dismiss(DismissPolicy::All),
        );

        let mut panel = Style::default();
        panel.layout.direction = FlexDirection::Column;
        panel.layout.width = Length::px(width);
        panel.layout.padding = Edges::all(4.0);
        panel.visual.background = theme.bg(BgToken::Container);
        panel.visual.border_color = theme.border(BorderToken::Level1);
        panel.layout.border = Edges::all(1.0);
        panel.visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        {
            let parts = panel;
            cx.set_layout(handle.root, parts.layout);
            cx.set_visual(handle.root, parts.visual);
        }

        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let mut rows = Vec::with_capacity(self.items.len());
        for (index, item) in self.items.iter().enumerate() {
            let row = cx.create_child(handle.root, NodeData::Div);
            let mut row_layout = LayoutStyle::default();
            let mut row_visual = VisualStyle::default();
            row_layout.direction = FlexDirection::Row;
            row_layout.align_items = AlignItems::Center;
            row_layout.height = Length::px(32.0);
            row_layout.padding = Edges::new(0.0, padding, 0.0, padding);
            row_visual.cursor = Cursor::Pointer;
            let hovered = self.hovered == Some(row);
            if self.selected == Some(index) {
                row_visual.background = theme.brand(Shade::Light);
                row_visual.color = theme.text(TextToken::Brand);
            } else {
                row_visual.color = theme.text(TextToken::Primary);
                if hovered {
                    row_visual.background = theme.bg(BgToken::ContainerHover);
                }
            }
            cx.set_layout(row, row_layout);
            cx.set_visual(row, row_visual.clone());

            // 选项行与触发器的文案用同一套垂直居中口径。
            let text_layout = LayoutStyle::default();

            let mut text_visual = VisualStyle::default();
            text_visual.inherit_color = true;
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(text, text_layout);
            cx.set_visual(text, text_visual.clone());
            rows.push(row);
        }

        self.open = Some(MenuItemOverlay { handle, rows });
        self.apply_trigger(cx);
    }

    /// 收起菜单（连内容子树一起删）。
    pub fn close(&mut self, cx: &mut Ctx<'_>) {
        if let Some(menu) = self.open.take() {
            cx.close_overlay(menu.handle);
        }
        self.hovered = None;
        self.apply_trigger(cx);
    }

    /// 选中某一项：更新文案并收起。
    pub fn select(&mut self, cx: &mut Ctx<'_>, index: usize) {
        let Some(item) = self.items.get(index).cloned() else {
            return;
        };
        self.selected = Some(index);
        cx.set_text(self.label, item);
        self.close(cx);
    }

    fn trigger_style(&self, cx: &Ctx<'_>) -> Style {
        let theme = cx.theme();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(self.width);
        layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::SpaceBetween;
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        layout.border = Edges::all(1.0);
        visual.cursor = Cursor::Pointer;
        visual.background = theme.bg(BgToken::SpecialComponent);
        visual.color = theme.text(TextToken::Primary);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        visual.border_color = if self.hovered == Some(self.root) {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        Style { layout, visual }
    }

    fn apply_trigger(&self, cx: &mut Ctx<'_>) {
        {
            let parts = self.trigger_style(cx);
            cx.set_layout(self.root, parts.layout);
            cx.set_visual(self.root, parts.visual);
        }
        let arrow_color = if self.open.is_some() {
            cx.theme().brand(Shade::Base)
        } else {
            cx.theme().text(TextToken::Secondary)
        };
        cx.edit_visual(self.arrow, |visual| {
            visual.color = arrow_color;
            visual.pointer_events = PointerEvents::None;
        });
    }

    fn apply_options(&self, cx: &mut Ctx<'_>) {
        let Some(menu) = &self.open else {
            return;
        };
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        for (index, row) in menu.rows.iter().enumerate() {
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(32.0);
            layout.padding = Edges::new(0.0, padding, 0.0, padding);
            visual.cursor = Cursor::Pointer;
            if self.selected == Some(index) {
                visual.background = theme.brand(Shade::Light);
                visual.color = theme.text(TextToken::Brand);
            } else {
                visual.color = theme.text(TextToken::Primary);
                if self.hovered == Some(*row) {
                    visual.background = theme.bg(BgToken::ContainerHover);
                }
            }
            cx.set_layout(*row, layout);
            cx.set_visual(*row, visual.clone());
        }
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                if self.is_trigger(event.target) {
                    Some(self.root)
                } else {
                    self.option_at(event.target).and_then(|index| self.option_root(index))
                }
            }
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next == self.hovered {
            // 与本控件无关的进出（target 不是触发器也不是选项行）：放行给后面的控件。
            return if next.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = next;
        self.apply_trigger(cx);
        self.apply_options(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_trigger(cx);
        self.apply_options(cx);
    }
}
