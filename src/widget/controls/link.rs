//! `link` 控件：文字链接。

use super::util::font_spec;
use crate::dom::{
    Cursor, Element, EventFlow, LayoutStyle, NodeData, PointerEvents, TextVerticalAnchor, UiEvent, UiEventKind,
    VisualStyle, WidgetId,
};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{FontToken, Shade, TextToken};
use std::any::Any;
use std::sync::Arc;

/// 文字链接值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Link {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

pub(crate) struct LinkWidget {
    root: Element,
    label: Element,
    text: Arc<str>,
    hovered: bool,
}

enum LinkMsg {
    Text(Arc<str>),
}

impl Link {
    /// 在父节点下建一个链接。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let handle = cx.mount_control(parent, LinkWidget::new(Arc::from(text)));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 换文案。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.id, LinkMsg::Text(text.into()));
    }
}

impl LinkWidget {
    fn new(text: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            text,
            hovered: false,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut visual = VisualStyle::default();
        visual.cursor = Cursor::Pointer;
        cx.set_layout(self.root, LayoutStyle::default());
        cx.set_visual(self.root, visual);

        let mut label_visual = VisualStyle::default();
        label_visual.pointer_events = PointerEvents::None;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        label_visual.color = if self.hovered {
            theme.brand(Shade::Hover)
        } else {
            theme.text(TextToken::Primary)
        };
        cx.set_layout(self.label, LayoutStyle::default());
        cx.set_visual(self.label, label_visual);
    }
}

impl Widget for LinkWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        self.root = root;
        self.label = label;
        self.apply(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        let hovered = match &event.kind {
            UiEventKind::PointerEnter { .. } => true,
            UiEventKind::PointerLeave { .. } => false,
            _ => return EventFlow::Pass,
        };
        if hovered != self.hovered {
            self.hovered = hovered;
            self.apply(cx);
        }
        EventFlow::Pass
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
        let Some(LinkMsg::Text(text)) = msg.downcast_ref::<LinkMsg>() else {
            return false;
        };
        self.text = Arc::clone(text);
        cx.set_text(self.label, Arc::clone(text));
        true
    }
}
