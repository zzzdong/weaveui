//! `loading` 控件。

use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, RawCommand, TextVerticalAnchor, VisualStyle,
    WidgetId,
};
use crate::geom::Size;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{FontToken, PaddingLr, Shade, SizeToken, TextToken};
use std::any::Any;
use std::sync::Arc;

/// 加载指示值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Loading {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    icon: Element,
}

enum LoadingMsg {
    Message(Option<Arc<str>>),
}

pub(crate) struct LoadingWidget {
    root: Element,
    icon: Element,
    label: Option<Element>,
    message: Option<Arc<str>>,
    phase: f64,
    side: f64,
}

impl Loading {
    /// 在父节点下建一个加载指示（`message` 为空时只有图标）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, message: &str) -> Self {
        let message = (!message.is_empty()).then(|| Arc::from(message));
        let handle = cx.mount_control(parent, LoadingWidget::new(message));
        Self {
            id: handle.id,
            root: handle.root,
            icon: first_icon(cx, handle.root),
        }
    }

    /// 换文案（`None` 移除标签）。
    pub fn set_message(&self, cx: &mut Ctx<'_>, message: Option<&str>) {
        cx.tell(self.id, LoadingMsg::Message(message.map(Arc::from)));
    }

    /// 图标节点（测试 / 锚定用）。
    #[must_use]
    pub fn icon_root(&self) -> Element {
        self.icon
    }
}

fn first_icon(cx: &Ctx<'_>, root: Element) -> Element {
    cx.node(root)
        .and_then(|node| node.child_nodes().first().copied())
        .expect("加载指示必须有图标节点")
}

impl LoadingWidget {
    fn new(message: Option<Arc<str>>) -> Self {
        Self {
            root: Element::default(),
            icon: Element::default(),
            label: None,
            message,
            phase: 0.0,
            side: 20.0,
        }
    }

    fn write_message(&mut self, cx: &mut Ctx<'_>, message: Option<Arc<str>>) {
        self.message = message;
        match (self.message.clone(), self.label) {
            (Some(text), Some(label)) => cx.set_text(label, text),
            (None, Some(label)) => {
                cx.remove(label);
                self.label = None;
            }
            (Some(text), None) => {
                let theme = cx.theme_shared();
                let label = cx.create_child(
                    self.root,
                    NodeData::Text {
                        content: text,
                        font: font_spec(theme.font(FontToken::BodyMedium)),
                    },
                );
                let mut visual = VisualStyle::default();
                visual.color = theme.text(TextToken::Secondary);
                visual.text_vertical_anchor = TextVerticalAnchor::Cap;
                cx.set_layout(label, LayoutStyle::default());
                cx.set_visual(label, visual);
                self.label = Some(label);
            }
            (None, None) => {}
        }
    }

    fn apply_icon(&self, cx: &mut Ctx<'_>) {
        let center = self.side / 2.0;
        let mut visual = VisualStyle::default();
        visual.color = cx.theme().brand(Shade::Base);
        visual.transform = crate::geom::Affine::translate((center, center))
            * crate::geom::Affine::rotate(self.phase)
            * crate::geom::Affine::translate((-center, -center));
        cx.set_layout(self.icon, LayoutStyle::default());
        cx.set_visual(self.icon, visual);
    }
}

impl Widget for LoadingWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::Xs));

        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(gap, gap);
        cx.set_layout(root, layout);
        cx.set_visual(root, VisualStyle::default());

        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::Spinner,
                size: self.side,
            },
        );
        self.root = root;
        self.icon = icon;
        self.apply_icon(cx);
        self.write_message(cx, self.message.clone());
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_icon(cx);
        if let Some(label) = self.label {
            let theme = cx.theme_shared();
            let mut visual = VisualStyle::default();
            visual.color = theme.text(TextToken::Secondary);
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(label, LayoutStyle::default());
            cx.set_visual(label, visual);
        }
    }

    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.phase = (self.phase + dt * 2.4) % std::f64::consts::TAU;
        self.apply_icon(cx);
        cx.wake_in(1.0 / 60.0, self.tag());
    }

    fn on_command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        matches!(command, RawCommand::Timer { tag, .. } if *tag == self.tag())
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(LoadingMsg::Message(message)) = msg.downcast_ref::<LoadingMsg>() else {
            return false;
        };
        self.write_message(cx, message.clone());
        true
    }
}

impl LoadingWidget {
    fn tag(&self) -> u64 {
        self.icon.node().to_bits()
    }
}
