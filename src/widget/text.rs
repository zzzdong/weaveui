//! `text` 控件：叶子文本原语。

use std::any::Any;
use std::sync::Arc;

use super::ctx::{Ctx, StyleMsg, Widget};
use super::theme::TextToken;
use crate::dom::{Element, FontSpec, LayoutStyle, NodeData, TextVerticalAnchor, VisualStyle, WidgetId};

/// 文本叶子句柄。
#[derive(Debug, Clone, Copy)]
pub struct Text {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

enum TextMsg {
    Content(Arc<str>),
    Visual(Box<VisualStyle>),
}

pub(crate) struct TextWidget {
    root: Element,
    content: Arc<str>,
    font: FontSpec,
}

impl Text {
    /// 在父节点下建一段文本。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, content: impl Into<Arc<str>>, font: FontSpec) -> Self {
        let handle = cx.mount_control(parent, TextWidget::new(content.into(), font));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 换文本。
    pub fn set_text(&self, cx: &mut Ctx<'_>, content: impl Into<Arc<str>>) {
        cx.tell(self.id, TextMsg::Content(content.into()));
    }

    /// 覆盖视觉样式（调用方只传与文本相关的 `VisualStyle`）。
    pub fn set_visual(&self, cx: &mut Ctx<'_>, visual: VisualStyle) {
        cx.tell(self.id, TextMsg::Visual(Box::new(visual)));
    }
}

impl TextWidget {
    fn new(content: Arc<str>, font: FontSpec) -> Self {
        Self {
            root: Element::default(),
            content,
            font,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let mut visual = VisualStyle::default();
        visual.color = cx.theme().text(TextToken::Primary);
        visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        visual.inherit_color = true;
        cx.set_layout(self.root, LayoutStyle::default());
        cx.set_visual(self.root, visual);
    }
}

impl Widget for TextWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Text {
            content: Arc::clone(&self.content),
            font: self.font.clone(),
        });
        self.root = root;
        self.apply(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<TextMsg>() else {
            return false;
        };
        match msg {
            TextMsg::Content(content) => {
                self.content = Arc::clone(content);
                cx.set_text(self.root, Arc::clone(content));
            }
            TextMsg::Visual(visual) => cx.set_visual(self.root, (**visual).clone()),
        }
        true
    }
}
