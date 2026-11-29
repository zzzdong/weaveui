//! `message` 控件。

use super::ctx::{Ctx, OverlayHandle};
use super::theme::{BgToken, BorderToken, FontToken, RadiusToken, Shade, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, DismissPolicy, Element, FlexDirection, Icon, LayoutStyle, NodeData, OverlaySpec, PointerEvents,
    RawCommand, Style, TextVerticalAnchor, VisualStyle,
};
use crate::geom::{Corners, Edges};
use std::sync::Arc;

/// 消息语义；TDesign 里背景统一容器色，只有图标按类型着色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MessageTheme {
    /// 信息。
    #[default]
    Info,
    /// 成功。
    Success,
    /// 警告。
    Warning,
    /// 错误。
    Error,
}

/// 顶部居中消息条：自动关闭由宿主按 `RawCommand::Timer` 驱动。
///
/// `show` 会把"几秒后到期"的请求登记到当前 Widget 名下，到期后宿主收到
/// `RawCommand::Timer { tag }`，用 [`is_timer`](Self::is_timer) 认领并 [`close`](Self::close)。
pub struct Message {
    /// 浮层内容根。
    pub root: Element,
    handle: OverlayHandle,
    label: Element,
    tag: u64,
}

impl Message {
    /// 弹一条信息消息；`seconds` 秒后到期（宿主负责关闭）。
    pub fn show(cx: &mut Ctx<'_>, text: impl Into<Arc<str>>, seconds: f64) -> Self {
        Self::show_with_theme(cx, MessageTheme::Info, text, seconds)
    }

    /// 弹一条带语义图标的消息。
    pub fn show_with_theme(cx: &mut Ctx<'_>, kind: MessageTheme, text: impl Into<Arc<str>>, seconds: f64) -> Self {
        let theme = cx.theme_shared();
        let handle = cx.open_overlay(
            OverlaySpec::top_center()
                .offset_y(24.0)
                .fit_content()
                .dismiss(DismissPolicy::None),
        );

        let mut panel = Style::default();
        panel.layout.direction = FlexDirection::Row;
        panel.layout.align_items = AlignItems::Center;
        panel.layout.padding = Edges::new(10.0, 16.0, 10.0, 16.0);
        panel.layout.border = Edges::all(1.0);
        panel.visual.background = theme.bg(BgToken::Container);
        panel.visual.border_color = theme.border(BorderToken::Level2);
        panel.visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
        {
            let parts = panel;
            cx.set_layout(handle.root, parts.layout);
            cx.set_visual(handle.root, parts.visual);
        }

        let glyph = match kind {
            MessageTheme::Info => Icon::InfoCircle,
            MessageTheme::Success => Icon::CheckCircle,
            MessageTheme::Warning => Icon::WarningCircle,
            MessageTheme::Error => Icon::ErrorCircle,
        };
        let color = match kind {
            MessageTheme::Info => theme.brand(Shade::Base),
            MessageTheme::Success => theme.success(Shade::Base),
            MessageTheme::Warning => theme.warning(Shade::Base),
            MessageTheme::Error => theme.error(Shade::Base),
        };
        let icon = cx.create_child(
            handle.root,
            NodeData::Icon {
                icon: glyph,
                size: 18.0,
            },
        );
        let icon_layout = LayoutStyle::default();
        let mut icon_visual = VisualStyle::default();
        icon_visual.color = color;
        icon_visual.pointer_events = PointerEvents::None;
        cx.set_layout(icon, icon_layout);
        cx.set_visual(icon, icon_visual.clone());

        let label_layout = LayoutStyle::default();

        let mut label_visual = VisualStyle::default();
        label_visual.color = theme.text(TextToken::Primary);
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            handle.root,
            NodeData::Text {
                content: text.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(label, label_layout);
        cx.set_visual(label, label_visual.clone());

        let tag = handle.key.node().to_bits();
        cx.wake_in(seconds, tag);
        Self {
            root: handle.root,
            handle,
            label,
            tag,
        }
    }

    /// 关闭（幂等）。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        cx.close_overlay(self.handle);
    }

    /// 这条命令是否是自己的到期通知。
    #[must_use]
    pub fn is_timer(&self, command: &RawCommand) -> bool {
        matches!(command, RawCommand::Timer { tag, .. } if *tag == self.tag)
    }

    /// 换文案。
    pub fn set_text(&mut self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }
}
