//! `link` 控件：可点击文字链接。
//!
//! 悬停变色、发送 `LinkAction::Clicked` 给宿主；宿主通过 `on_child_action` 捕获
//! 并决定打开浏览器、复制或其它动作。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{
    Cursor, Element, EventFlow, NodeData, PointerEvents, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind,
};
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{FontToken, Shade, TextToken};

/// 宿主可监听的动作。
#[derive(Debug, Clone)]
pub enum LinkAction {
    /// 用户点击了链接；携带当前文案。
    Clicked(String),
}

/// 文字链接值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Link {
    /// 根节点。
    pub root: Element,
    label: Element,
}

super::util::impl_widget_handle!(Link);

pub(crate) struct LinkWidget {
    root: Element,
    label: Element,
    hovered: bool,
}

impl Link {
    /// 从 XML 属性创建链接。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let text = util_attr(attrs, "text").unwrap_or("");
        Self::build(cx, parent, text)
    }

    /// 在父节点下建一个链接。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let handle = cx.mount_control(parent, LinkWidget::new());
        let label = cx
            .node(handle.root)
            .and_then(|node| node.child_nodes().first().copied())
            .expect("链接必须有文本节点");
        cx.set_text(label, text);
        Self {
            root: handle.root,
            label,
        }
    }

    /// 换文案：直接写文本节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }
}

impl LinkWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            hovered: false,
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let color = if self.hovered {
            theme.brand(Shade::Hover)
        } else {
            theme.text(TextToken::Primary)
        };
        cx.edit_visual(self.root, |visual| visual.cursor = Cursor::Pointer);
        cx.edit_visual(self.label, |visual| {
            visual.pointer_events = PointerEvents::None;
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            visual.color = color;
        });
    }
}

impl Widget for LinkWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        self.root = root;
        self.label = label;
        self.render(cx);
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
            self.render(cx);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(key), .. } = command
            && *key == self.root
        {
            let text = cx
                .node(self.label)
                .map(|n| match n.data() {
                    NodeData::Text { content, .. } => content.to_string(),
                    _ => String::new(),
                })
                .unwrap_or_default();
            cx.notify_parent(LinkAction::Clicked(text));
            return true;
        }
        false
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Link {
    fn kind(&self) -> &'static str {
        "<Link>"
    }
    fn node(&self) -> Element {
        self.root
    }
}
