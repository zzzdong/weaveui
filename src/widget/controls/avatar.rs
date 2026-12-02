//! `avatar` 控件：文字头像。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle, WidgetId};
use crate::geom::Corners;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{ColorToken, Family, FontToken, RadiusToken, Shade, TextToken};

/// 头像句柄。
#[derive(Debug, Clone, Copy)]
pub struct Avatar {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    /// 文字节点。
    pub label: Element,
}

enum AvatarMsg {
    Text(Arc<str>),
}

pub(crate) struct AvatarWidget {
    root: Element,
    label: Element,
    text: Arc<str>,
    size: f64,
}

impl Avatar {
    /// 在父节点下建一个头像，取 `text` 首字符。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str, size: f64) -> Self {
        let handle = cx.mount_control(parent, AvatarWidget::new(Arc::from(text), size));
        let root = handle.root;
        let label = cx
            .node(root)
            .and_then(|node| node.child_nodes().first().copied())
            .expect("头像必须有文字节点");
        Self {
            id: handle.id,
            root,
            label,
        }
    }

    /// 改头像文字（仍取首字符）。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.tell(self.id, AvatarMsg::Text(Arc::from(text)));
    }
}

fn initial(text: &str) -> Arc<str> {
    Arc::from(text.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_string()))
}

impl AvatarWidget {
    fn new(text: Arc<str>, size: f64) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            text,
            size,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(self.size);
        layout.height = Length::px(self.size);
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::Center;
        visual.background = theme.color(ColorToken::Functional(Family::Brand, Shade::Focus));
        visual.color = theme.text(TextToken::Brand);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Round));
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
    }
}

impl Widget for AvatarWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: initial(&self.text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(label, LayoutStyle::default());
        self.root = root;
        self.label = label;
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
        let Some(AvatarMsg::Text(text)) = msg.downcast_ref::<AvatarMsg>() else {
            return false;
        };
        self.text = Arc::clone(text);
        cx.set_text(self.label, initial(text));
        true
    }
}
