//! `alert` 控件：TDesign 语义告警条。

use super::ctx::Ctx;
use super::theme::{ControlTone, FontToken, RadiusToken, TextToken};
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents, VisualStyle};
use crate::geom::{Corners, Edges};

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
pub struct Alert {
    /// 根节点。
    pub root: Element,
    /// 文案节点。
    pub message: Element,
}

impl Alert {
    /// 在父节点下建一条告警。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, kind: AlertTheme, message: &str) -> Self {
        let theme = cx.theme_shared();
        let tone = match kind {
            AlertTheme::Info => ControlTone::Primary,
            AlertTheme::Success => ControlTone::Success,
            AlertTheme::Warning => ControlTone::Warning,
            AlertTheme::Error => ControlTone::Danger,
        };
        let colors = theme.tone(tone);
        let icon = match kind {
            AlertTheme::Info => Icon::InfoCircle,
            AlertTheme::Success => Icon::CheckCircle,
            AlertTheme::Warning => Icon::WarningCircle,
            AlertTheme::Error => Icon::ErrorCircle,
        };

        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.padding = Edges::new(8.0, 12.0, 8.0, 12.0);
        layout.gap = crate::geom::Size::new(8.0, 0.0);
        visual.background = colors.light;
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let icon_node = cx.create_child(
            root,
            NodeData::Icon {
                icon,
                size: theme.font(FontToken::BodyMedium).size,
            },
        );
        let icon_layout = LayoutStyle::default();
        let mut icon_visual = VisualStyle::default();
        icon_visual.color = colors.accent;
        icon_visual.pointer_events = PointerEvents::None;
        cx.set_layout(icon_node, icon_layout);
        cx.set_visual(icon_node, icon_visual.clone());

        let message = cx.create_child(
            root,
            NodeData::Text {
                content: message.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let text_layout = LayoutStyle::default();
        let mut text_visual = VisualStyle::default();
        // TDesign：浅 focus 背景只表达语义，正文仍是主文字色。
        text_visual.color = theme.text(TextToken::Primary);
        cx.set_layout(message, text_layout);
        cx.set_visual(message, text_visual.clone());
        Self { root, message }
    }
}
