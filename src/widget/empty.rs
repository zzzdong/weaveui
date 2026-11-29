//! `empty` 控件：空状态插画与说明。

use super::ctx::Ctx;
use super::theme::{FontToken, TextToken};
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents, VisualStyle};
use crate::geom::Size;

/// 空状态句柄。
pub struct Empty {
    /// 根节点。
    pub root: Element,
    /// 说明节点。
    pub text: Element,
}

impl Empty {
    /// 在父节点下建一个空状态。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Column;
        layout.align_items = AlignItems::Center;
        layout.padding = crate::geom::Edges::all(24.0);
        layout.gap = Size::new(0.0, 8.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::InfoCircle,
                size: 48.0,
            },
        );
        let icon_layout = LayoutStyle::default();
        let mut icon_visual = VisualStyle::default();
        icon_visual.color = theme.text(TextToken::Placeholder);
        icon_visual.pointer_events = PointerEvents::None;
        cx.set_layout(icon, icon_layout);
        cx.set_visual(icon, icon_visual.clone());

        let text = cx.create_child(
            root,
            NodeData::Text {
                content: text.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let text_layout = LayoutStyle::default();
        let mut text_visual = VisualStyle::default();
        text_visual.color = theme.text(TextToken::Secondary);
        cx.set_layout(text, text_layout);
        cx.set_visual(text, text_visual.clone());
        Self { root, text }
    }
}
