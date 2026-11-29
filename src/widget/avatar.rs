//! `avatar` 控件：文字头像。

use super::ctx::Ctx;
use super::theme::{ColorToken, Family, FontToken, RadiusToken, Shade, TextToken};
use super::util::font_spec;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle};
use crate::geom::Corners;

/// 头像句柄。
pub struct Avatar {
    /// 根节点。
    pub root: Element,
    /// 文字节点。
    pub label: Element,
}

impl Avatar {
    /// 在父节点下建一个头像，取 `text` 首字符。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str, size: f64) -> Self {
        let theme = cx.theme_shared();
        let background = theme.color(ColorToken::Functional(Family::Brand, Shade::Focus));
        let initial = text.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_string());
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(size);
        layout.height = Length::px(size);
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::Center;
        visual.background = background;
        visual.color = theme.text(TextToken::Brand);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Round));
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let label = cx.create_child(
            root,
            NodeData::Text {
                content: initial.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        Self { root, label }
    }

    /// 改头像文字（仍取首字符）。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        let initial = text.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_string());
        cx.set_text(self.label, initial);
    }
}
