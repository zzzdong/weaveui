//! `tag` 控件。

use super::ctx::Ctx;
use super::theme::{ControlHeight, ControlTone, FontToken, PaddingLr, RadiusToken, SizeToken};
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, TextVerticalAnchor, VisualStyle};
use crate::geom::{Corners, Edges};
use std::sync::Arc;

/// 浅底标签。
#[derive(Debug, Clone, Copy)]
pub struct Tag {
    /// 根节点。
    pub root: Element,
    /// 文本子节点。
    pub label: Element,
}

impl Tag {
    /// 在父节点下建一个浅底标签。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>, tone: ControlTone) -> Self {
        let theme = cx.theme_shared();
        let palette = theme.tone(tone);
        let height = theme.px(SizeToken::Comp(ControlHeight::Xs));
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        layout.height = Length::px(height);
        visual.background = palette.light;
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let text_layout = LayoutStyle::default();

        let mut text_visual = VisualStyle::default();
        text_visual.color = palette.on_light;
        text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: text.into(),
                font: font_spec(theme.font(FontToken::BodySmall)),
            },
        );
        cx.set_layout(label, text_layout);
        cx.set_visual(label, text_visual.clone());
        Self { root, label }
    }

    /// 换文案。
    pub fn set_text(&mut self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }
}
