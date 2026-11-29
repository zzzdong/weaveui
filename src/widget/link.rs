//! `link` 控件：文字链接。

use super::ctx::Ctx;
use super::theme::{FontToken, Shade, TextToken};
use super::util::font_spec;
use crate::dom::{
    Cursor, Element, EventFlow, LayoutStyle, NodeData, PointerEvents, TextVerticalAnchor, UiEvent, UiEventKind,
    VisualStyle,
};

/// 文字链接句柄。
pub struct Link {
    /// 根节点。
    pub root: Element,
    label: Element,
    hovered: bool,
}

impl Link {
    /// 在父节点下建一个链接。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: text.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let label_layout = LayoutStyle::default();
        let mut label_visual = VisualStyle::default();
        label_visual.pointer_events = PointerEvents::None;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        cx.set_layout(label, label_layout);
        cx.set_visual(label, label_visual.clone());
        let link = Self {
            root,
            label,
            hovered: false,
        };
        link.apply(cx);
        link
    }

    /// 节点级指针事件：悬停时换强调色。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        let hovered = match &event.kind {
            UiEventKind::PointerEnter { .. } => true,
            UiEventKind::PointerLeave { .. } => false,
            _ => return EventFlow::Pass,
        };
        if hovered == self.hovered {
            return EventFlow::Handled;
        }
        self.hovered = hovered;
        self.apply(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建颜色。
    pub fn sync(&self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        visual.cursor = Cursor::Pointer;
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual.clone());
        let label_layout = LayoutStyle::default();
        let mut label_visual = VisualStyle::default();
        label_visual.pointer_events = PointerEvents::None;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        // TDesign：默认链接是主文字色，hover 才变成品牌 hover 色。
        label_visual.color = if self.hovered {
            theme.brand(Shade::Hover)
        } else {
            theme.text(TextToken::Primary)
        };
        cx.set_layout(self.label, label_layout);
        cx.set_visual(self.label, label_visual.clone());
    }
}
