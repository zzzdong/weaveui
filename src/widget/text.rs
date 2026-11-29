//! `text` 控件。

use super::ctx::Ctx;
use super::theme::TextToken;
use crate::dom::{Element, FontSpec, LayoutStyle, NodeData, TextVerticalAnchor, VisualStyle};
use std::sync::Arc;

/// 文本叶子句柄。
#[derive(Debug, Clone, Copy)]
pub struct Text {
    /// 根节点。
    pub root: Element,
}

impl Text {
    /// 在父节点下建一段文本。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, content: impl Into<Arc<str>>, font: FontSpec) -> Self {
        let data = NodeData::Text {
            content: content.into(),
            font,
        };
        let root = cx.create_child(parent, data);
        let layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        visual.color = cx.theme().text(TextToken::Primary);
        visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        visual.inherit_color = true;
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root }
    }

    /// 换文本。
    pub fn set_text(&mut self, cx: &mut Ctx<'_>, content: impl Into<Arc<str>>) {
        cx.set_text(self.root, content);
    }
}
