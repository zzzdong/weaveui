//! `alert` 控件：TDesign 语义告警条。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents};
use crate::geom::{Corners, Edges, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{ControlTone, FontToken, RadiusToken, ShadowToken, TextToken};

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

impl AlertTheme {
    #[cfg(feature = "markup")]
    pub fn from_xml_attr(value: Option<&str>) -> Self {
        match value {
            Some("success") => Self::Success,
            Some("warning") => Self::Warning,
            Some("error") => Self::Error,
            _ => Self::Info,
        }
    }
}

/// 告警条句柄。
#[derive(Debug, Clone, Copy)]
pub struct Alert {
    /// 根节点。
    pub root: Element,
    /// 文案节点。
    pub message: Element,
}

super::util::impl_widget_handle!(Alert);

pub(crate) struct AlertWidget {
    root: Element,
    icon: Element,
    message: Element,
    kind: AlertTheme,
}

impl Alert {
    /// 从 XML 属性创建告警。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let kind = AlertTheme::from_xml_attr(util_attr(attrs, "kind"));
        let message = util_attr(attrs, "message").unwrap_or("");
        Self::build(cx, parent, kind, message)
    }

    /// 在父节点下建一条告警。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, kind: AlertTheme, message: &str) -> Self {
        let handle = cx.mount_control(parent, AlertWidget::new(kind));
        let message_node = {
            let children = cx.node(handle.root).expect("告警根节点存在").child_nodes();
            children[1]
        };
        cx.set_text(message_node, message);
        Self {
            root: handle.root,
            message: message_node,
        }
    }

    /// 换文案：直接写文本节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.set_text(self.message, text);
    }
}

impl AlertWidget {
    fn new(kind: AlertTheme) -> Self {
        Self {
            root: Element::default(),
            icon: Element::default(),
            message: Element::default(),
            kind,
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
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
        let icon_size = theme.font(FontToken::BodyMedium).size;
        let radius = theme.radius(RadiusToken::Default);
        let text_color = theme.text(TextToken::Primary);
        let shadow = cx.theme().shadow(ShadowToken::One);
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.padding = Edges::new(8.0, 12.0, 8.0, 12.0);
            layout.gap = Size::new(8.0, 0.0);
        });
        cx.edit_visual(self.root, |visual| {
            visual.background = colors.light;
            visual.corner_radius = Corners::all(radius);
            visual.shadow = Some(shadow);
        });
        cx.set_data(self.icon, NodeData::Icon { icon, size: icon_size });
        cx.edit_visual(self.icon, |visual| {
            visual.color = colors.accent;
            visual.pointer_events = PointerEvents::None;
        });
        cx.edit_visual(self.message, |visual| visual.color = text_color);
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
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(icon, LayoutStyle::default());
        cx.set_layout(message, LayoutStyle::default());
        self.root = root;
        self.icon = icon;
        self.message = message;
        self.render(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Alert {
    fn kind(&self) -> &'static str {
        "<Alert>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        Alert::set_text(self, cx, value);
    }
}
