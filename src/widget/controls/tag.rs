//! `tag` 控件。

use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, TextVerticalAnchor, VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{ControlHeight, ControlTone, FontToken, PaddingLr, RadiusToken, SizeToken};
use std::any::Any;
use std::sync::Arc;

/// 浅底标签值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Tag {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    /// 文本子节点（外部探针用）。
    pub label: Element,
}

enum TagMsg {
    Text(Arc<str>),
}

pub(crate) struct TagWidget {
    root: Element,
    label: Element,
    text: Arc<str>,
    tone: ControlTone,
}

impl Tag {
    /// 在父节点下建一个浅底标签。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>, tone: ControlTone) -> Self {
        let text = text.into();
        let handle = cx.mount_control(parent, TagWidget::new(Arc::clone(&text), tone));
        Self {
            id: handle.id,
            root: handle.root,
            label: first_text(cx, handle.root),
        }
    }

    /// 换文案。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.id, TagMsg::Text(text.into()));
    }
}

fn first_text(cx: &Ctx<'_>, root: Element) -> Element {
    cx.node(root)
        .and_then(|node| node.child_nodes().first().copied())
        .expect("标签必须有文本节点")
}

impl TagWidget {
    fn new(text: Arc<str>, tone: ControlTone) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            text,
            tone,
        }
    }

    fn apply_root(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let palette = theme.tone(self.tone);
        let height = theme.px(SizeToken::Comp(ControlHeight::Xs));
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        layout.height = Length::px(height);
        visual.background = palette.light;
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
    }
}

impl Widget for TagWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let palette = theme.tone(self.tone);
        let root = cx.create(NodeData::Div);
        let mut text_visual = VisualStyle::default();
        text_visual.color = palette.on_light;
        text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodySmall)),
            },
        );
        cx.set_layout(label, LayoutStyle::default());
        cx.set_visual(label, text_visual);
        self.root = root;
        self.label = label;
        self.apply_root(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_root(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(TagMsg::Text(text)) = msg.downcast_ref::<TagMsg>() else {
            return false;
        };
        self.text = Arc::clone(text);
        cx.set_text(self.label, Arc::clone(text));
        true
    }
}
