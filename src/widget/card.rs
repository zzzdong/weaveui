//! `card` 控件：标题 + 内容区容器。

use super::ctx::Ctx;
use super::theme::{BorderToken, FontToken, RadiusToken, SizeToken};
use super::util::font_spec;
use crate::dom::{Element, FlexDirection, LayoutStyle, NodeData, VisualStyle};
use crate::geom::{Corners, Edges, Size};

/// 卡片句柄；宿主往 `body` 里建自己的子树。
pub struct Card {
    /// 根节点。
    pub root: Element,
    /// 标题节点。
    pub title: Element,
    /// 内容容器。
    pub body: Element,
}

impl Card {
    /// 在父节点下建一张卡片。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Column;
        // TDesign：card body/header 的 paddingTB-l / paddingLR-xl。
        layout.padding = Edges::new(16.0, 24.0, 16.0, 24.0);
        layout.gap = Size::new(0.0, theme.px(SizeToken::Spacer));
        layout.border = Edges::all(1.0);
        visual.background = theme.bg(super::theme::BgToken::Container);
        visual.border_color = theme.border(BorderToken::Level1);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let title = cx.create_child(
            root,
            NodeData::Text {
                content: title.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let body = cx.create_child(root, NodeData::Div);
        let mut body_layout = LayoutStyle::default();
        let body_visual = VisualStyle::default();
        body_layout.flex_grow = 1.0;
        cx.set_layout(body, body_layout);
        cx.set_visual(body, body_visual.clone());
        Self { root, title, body }
    }
}
