//! `breadcrumb` 控件：面包屑导航（TDesign：普通项占位灰，当前项主色，hover 品牌色）。

use super::ctx::Ctx;
use super::theme::{FontToken, Shade, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, EventFlow, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents, UiEvent, UiEventKind,
    VisualStyle,
};
use crate::geom::Size;

/// 面包屑句柄。
pub struct Breadcrumb {
    /// 根节点。
    pub root: Element,
    /// 各级文案节点。
    pub items: Vec<Element>,
    hovered: Option<Element>,
}

impl Breadcrumb {
    /// 在父节点下建一条面包屑；最后一级是当前项。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str]) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(4.0, 0.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let mut items = Vec::with_capacity(labels.len());
        for (index, label) in labels.iter().enumerate() {
            let node = cx.create_child(
                root,
                NodeData::Text {
                    content: (*label).into(),
                    font: font_spec(theme.font(FontToken::BodySmall)),
                },
            );
            items.push(node);
            if index + 1 < labels.len() {
                let separator = cx.create_child(
                    root,
                    NodeData::Icon {
                        icon: Icon::ChevronRight,
                        size: 12.0,
                    },
                );
                let sep_layout = LayoutStyle::default();
                let mut sep_visual = VisualStyle::default();
                sep_visual.color = theme.text(TextToken::Placeholder);
                sep_visual.pointer_events = PointerEvents::None;
                cx.set_layout(separator, sep_layout);
                cx.set_visual(separator, sep_visual.clone());
            }
        }
        let breadcrumb = Self {
            root,
            items,
            hovered: None,
        };
        breadcrumb.apply(cx);
        breadcrumb
    }

    /// 节点级指针事件：非当前项 hover 变品牌色。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.items.iter().copied().find(|node| *node == event.target),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next == self.hovered {
            return if next.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = next;
        self.apply(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建文字色。
    pub fn sync(&self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let last = self.items.len().saturating_sub(1);
        for (index, node) in self.items.iter().enumerate() {
            let layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            visual.color = if index == last {
                theme.text(TextToken::Primary)
            } else if self.hovered == Some(*node) {
                theme.brand(Shade::Base)
            } else {
                theme.text(TextToken::Placeholder)
            };
            cx.set_layout(*node, layout);
            cx.set_visual(*node, visual.clone());
        }
    }
}
