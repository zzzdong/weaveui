//! `alert` 控件：TDesign 语义告警条。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents, VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{ControlTone, FontToken, RadiusToken, TextToken};

/// 告警语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlertTheme {
    /// 信息（品牌色）。
    #[default]
    Info,
    /// 成功。
    Success,
    /// 警告。
    Warning,
    /// 错误 / 危险。
    Error,
}

/// 告警条句柄。
#[derive(Debug, Clone, Copy)]
pub struct Alert {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    /// 文案节点。
    pub message: Element,
}

enum AlertMsg {
    Text(Arc<str>),
}

pub(crate) struct AlertWidget {
    root: Element,
    icon: Element,
    message: Element,
    kind: AlertTheme,
    text: Arc<str>,
}

impl Alert {
    /// 在父节点下建一条告警。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, kind: AlertTheme, message: &str) -> Self {
        let handle = cx.mount_control(parent, AlertWidget::new(kind, Arc::from(message)));
        let root = handle.root;
        let children = cx.node(root).expect("告警根节点存在").child_nodes();
        Self {
            id: handle.id,
            root,
            message: children[1],
        }
    }

    /// 换文案。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.tell(self.id, AlertMsg::Text(Arc::from(text)));
    }
}

impl AlertWidget {
    fn new(kind: AlertTheme, text: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            icon: Element::default(),
            message: Element::default(),
            kind,
            text,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let tone = match self.kind {
            AlertTheme::Info => ControlTone::Primary,
            AlertTheme::Success => ControlTone::Success,
            AlertTheme::Warning => ControlTone::Warning,
            AlertTheme::Error => ControlTone::Danger,
        };
        let colors = theme.tone(tone);
        let icon = match self.kind {
            AlertTheme::Info => Icon::InfoCircle,
            AlertTheme::Success => Icon::CheckCircle,
            AlertTheme::Warning => Icon::WarningCircle,
            AlertTheme::Error => Icon::ErrorCircle,
        };
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.padding = Edges::new(8.0, 12.0, 8.0, 12.0);
        layout.gap = Size::new(8.0, 0.0);
        visual.background = colors.light;
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);

        cx.set_data(
            self.icon,
            NodeData::Icon {
                icon,
                size: theme.font(FontToken::BodyMedium).size,
            },
        );
        let mut icon_visual = VisualStyle::default();
        icon_visual.color = colors.accent;
        icon_visual.pointer_events = PointerEvents::None;
        cx.set_layout(self.icon, LayoutStyle::default());
        cx.set_visual(self.icon, icon_visual);

        let mut text_visual = VisualStyle::default();
        text_visual.color = theme.text(TextToken::Primary);
        cx.set_layout(self.message, LayoutStyle::default());
        cx.set_visual(self.message, text_visual);
    }
}

impl Widget for AlertWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::InfoCircle,
                size: theme.font(FontToken::BodyMedium).size,
            },
        );
        let message = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        self.root = root;
        self.icon = icon;
        self.message = message;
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
        let Some(AlertMsg::Text(text)) = msg.downcast_ref::<AlertMsg>() else {
            return false;
        };
        self.text = Arc::clone(text);
        cx.set_text(self.message, Arc::clone(text));
        true
    }
}
