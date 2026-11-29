//! `checkbox` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, BorderToken, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length, NodeData, Style,
    TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges, Size};
use std::sync::Arc;

/// 复选框：勾选状态由宿主驱动（点击 `root` 后调用 `toggle`）。
#[derive(Debug, Clone, Copy)]
pub struct Checkbox {
    /// 根节点（点击目标）。
    pub root: Element,
    boxed: Element,
    label: Element,
    marker: Option<Element>,
    checked: bool,
    hovered: bool,
}

impl Checkbox {
    fn box_style(&self, cx: &Ctx<'_>) -> Style {
        let theme = cx.theme();
        let icon = theme.px(SizeToken::Icon);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(icon);
        layout.height = Length::px(icon);
        layout.justify_content = JustifyContent::Center;
        layout.align_items = AlignItems::Center;
        layout.border = Edges::all(1.0);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        visual.background = if self.checked {
            theme.brand(Shade::Base)
        } else {
            theme.bg(BgToken::Container)
        };
        visual.border_color = if self.checked || self.hovered {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        Style { layout, visual }
    }

    fn apply_box(&self, cx: &mut Ctx<'_>) {
        {
            let parts = self.box_style(cx);
            cx.set_layout(self.boxed, parts.layout);
            cx.set_visual(self.boxed, parts.visual);
        }
    }

    /// 在父节点下建一个复选框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: impl Into<Arc<str>>, checked: bool) -> Self {
        let theme = cx.theme_shared();
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(gap, gap);
        visual.cursor = Cursor::Pointer;
        visual.color = theme.text(TextToken::Primary);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let boxed = cx.create_child(root, NodeData::Div);

        let text_layout = LayoutStyle::default();

        let mut text_visual = VisualStyle::default();
        text_visual.inherit_color = true;
        text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: label.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(label, text_layout);
        cx.set_visual(label, text_visual.clone());

        let mut checkbox = Self {
            root,
            boxed,
            label,
            marker: None,
            checked: false,
            hovered: false,
        };
        checkbox.set_checked(cx, checked);
        checkbox
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        // 命中常落在方框上（行内文字穿透到根），两者都算本控件。
        if event.target != self.root && event.target != self.boxed {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            _ => return EventFlow::Pass,
        }
        self.apply_box(cx);
        EventFlow::Handled
    }

    /// 是否勾选。
    #[must_use]
    pub fn is_checked(&self) -> bool {
        self.checked
    }

    /// 方框节点（样式探针 / 测试用）。
    #[must_use]
    pub fn box_root(&self) -> Element {
        self.boxed
    }

    /// 反选。
    pub fn toggle(&mut self, cx: &mut Ctx<'_>) {
        self.set_checked(cx, !self.checked);
    }

    /// 写入勾选态：改方框配色，并按需插入/删除勾号。
    pub fn set_checked(&mut self, cx: &mut Ctx<'_>, checked: bool) {
        self.checked = checked;
        self.apply_box(cx);
        let icon = cx.theme().px(SizeToken::Icon);
        match (checked, self.marker) {
            (true, None) => {
                let marker = cx.create_child(
                    self.boxed,
                    NodeData::Icon {
                        icon: Icon::Check,
                        size: icon,
                    },
                );
                let mark_layout = LayoutStyle::default();
                let mut mark_visual = VisualStyle::default();
                mark_visual.color = cx.theme().text(TextToken::Anti);
                cx.set_layout(marker, mark_layout);
                cx.set_visual(marker, mark_visual.clone());
                self.marker = Some(marker);
            }
            (false, Some(marker)) => {
                cx.remove(marker);
                self.marker = None;
            }
            _ => {}
        }
    }

    /// 换标签文案。
    pub fn set_label(&mut self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }

    /// 从当前主题重建样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_box(cx);
        if let Some(marker) = self.marker {
            let mark_layout = LayoutStyle::default();
            let mut mark_visual = VisualStyle::default();
            mark_visual.color = cx.theme().text(TextToken::Anti);
            cx.set_layout(marker, mark_layout);
            cx.set_visual(marker, mark_visual.clone());
        }
    }
}
