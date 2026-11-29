//! `divider` 控件。

use super::ctx::Ctx;
use super::theme::BorderToken;
use crate::dom::{Element, LayoutStyle, Length, NodeData, VisualStyle};

/// 一条分隔线（1 逻辑像素，撑满父宽）。
#[derive(Debug, Clone, Copy)]
pub struct Divider {
    /// 根节点。
    pub root: Element,
}

impl Divider {
    /// 在父节点下建一条分隔线。
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.height = Length::px(1.0);
        visual.background = cx.theme().border(BorderToken::Level1);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root }
    }
}
