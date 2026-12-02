//! `empty` 控件：空状态插画与说明。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents, VisualStyle, WidgetId,
};
use crate::geom::{Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{FontToken, TextToken};

/// 空状态句柄。
#[derive(Debug, Clone, Copy)]
pub struct Empty {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    /// 说明节点。
    pub text: Element,
}

enum EmptyMsg {
    Text(Arc<str>),
}

pub(crate) struct EmptyWidget {
    root: Element,
    icon: Element,
    text: Element,
    message: Arc<str>,
}

impl Empty {
    /// 在父节点下建一个空状态。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let handle = cx.mount_control(parent, EmptyWidget::new(Arc::from(text)));
        let root = handle.root;
        let children = cx.node(root).expect("空状态根节点存在").child_nodes();
        Self {
            id: handle.id,
            root,
            text: children[1],
        }
    }

    /// 换说明文案。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.tell(self.id, EmptyMsg::Text(Arc::from(text)));
    }
}

impl EmptyWidget {
    fn new(message: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            icon: Element::default(),
            text: Element::default(),
            message,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Column;
        layout.align_items = AlignItems::Center;
        layout.padding = Edges::all(24.0);
        layout.gap = Size::new(0.0, 8.0);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, VisualStyle::default());

        let mut icon_visual = VisualStyle::default();
        icon_visual.color = theme.text(TextToken::Placeholder);
        icon_visual.pointer_events = PointerEvents::None;
        cx.set_layout(self.icon, LayoutStyle::default());
        cx.set_visual(self.icon, icon_visual);

        let mut text_visual = VisualStyle::default();
        text_visual.color = theme.text(TextToken::Secondary);
        cx.set_layout(self.text, LayoutStyle::default());
        cx.set_visual(self.text, text_visual);
    }
}

impl Widget for EmptyWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::InfoCircle,
                size: 48.0,
            },
        );
        let text = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.message),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        self.root = root;
        self.icon = icon;
        self.text = text;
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
        let Some(EmptyMsg::Text(text)) = msg.downcast_ref::<EmptyMsg>() else {
            return false;
        };
        self.message = Arc::clone(text);
        cx.set_text(self.text, Arc::clone(text));
        true
    }
}
