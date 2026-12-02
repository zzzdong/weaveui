//! `divider` 控件。

use std::any::Any;

use crate::dom::{Element, LayoutStyle, Length, NodeData, VisualStyle, WidgetId};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::BorderToken;

/// 一条分隔线（1 逻辑像素，撑满父宽）。
#[derive(Debug, Clone, Copy)]
pub struct Divider {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

enum DividerMsg {
    Width(f64),
    MarginTop(f64),
}

pub(crate) struct DividerWidget {
    root: Element,
    width: Option<f64>,
}

impl Divider {
    /// 在父节点下建一条分隔线。
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let handle = cx.mount_control(parent, DividerWidget::new());
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 设置分隔线宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.tell(self.id, DividerMsg::Width(width));
    }

    /// 设置上外边距。
    pub fn set_margin_top(&self, cx: &mut Ctx<'_>, margin: f64) {
        cx.tell(self.id, DividerMsg::MarginTop(margin));
    }
}

impl DividerWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            width: None,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        if let Some(width) = self.width {
            layout.width = Length::px(width);
        }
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
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<DividerMsg>() else {
            return false;
        };
        match msg {
            DividerMsg::Width(width) => {
                self.width = Some(*width);
                self.apply(cx);
            }
            DividerMsg::MarginTop(margin) => cx.edit_layout(self.root, |layout| {
                layout.margin.top = *margin;
            }),
        }
        true
    }
}
