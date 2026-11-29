//! `scroll` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, MiscToken};
use crate::dom::{Element, LayoutStyle, Length, NodeData, PrimitiveState, VisualStyle};

/// 通用滚动容器：把任意子树放进一个 `ScrollView` 节点。
#[derive(Debug, Clone, Copy)]
pub struct Scroll {
    /// 根节点（就是 `ScrollView`，内容作为它的子节点）。
    pub root: Element,
}

impl Scroll {
    /// 在父节点下建一个滚动容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, width: f64, height: f64) -> Self {
        let theme = cx.theme_shared();
        let scrollbar = crate::dom::ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: crate::dom::ScrollbarVisibility::Auto,
        };
        let root = cx.create_child(
            parent,
            NodeData::Scroll {
                axis: crate::dom::ScrollAxis::Vertical,
                scrollbar,
            },
        );
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(width);
        layout.height = Length::px(height);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root }
    }

    /// 当前滚动偏移（`ScrollState` 是唯一真相）。
    #[must_use]
    pub fn offset(&self, cx: &Ctx<'_>) -> f64 {
        let Some(node) = cx.node(self.root) else {
            return 0.0;
        };
        match &node.state().primitive {
            PrimitiveState::ScrollView(scroll) => scroll.offset,
            _ => 0.0,
        }
    }
}
