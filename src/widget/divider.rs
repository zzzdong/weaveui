//! `divider` 控件。

use std::any::Any;

use super::ctx::{Ctx, StyleMsg, Widget};
use super::theme::BorderToken;
use crate::dom::{Element, LayoutStyle, Length, NodeData, VisualStyle};

/// 一条分隔线（1 逻辑像素，撑满父宽）。
#[derive(Debug, Clone, Copy)]
pub struct Divider {
    /// 根节点。
    pub root: Element,
}

pub(crate) struct DividerWidget {
    root: Element,
}

impl Divider {
    /// 在父节点下建一条分隔线。
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let handle = cx.mount_control(parent, DividerWidget::new());
        Self { root: handle.root }
    }
}

impl DividerWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.height = Length::px(1.0);
        visual.background = cx.theme().border(BorderToken::Level1);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
    }
}

impl Widget for DividerWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.root = root;
        self.apply(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        let Some(style) = msg.downcast_ref::<StyleMsg>() else {
            return false;
        };
        cx.set_layout(self.root, style.layout);
        cx.set_visual(self.root, style.visual.clone());
        true
    }
}
