//! `message` 控件。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, DismissPolicy, Display, Element, FlexDirection, Icon, LayoutStyle, NodeData, OverlaySpec,
    PointerEvents, RawCommand, Style, TextVerticalAnchor, VisualStyle,
};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, OverlayHandle, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, RadiusToken, Shade, TextToken};

/// 消息语义。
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

/// 消息关闭后向宿主报告。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageAction {
    /// 浮层已经关闭，可清理句柄。
    Closed,
}

/// 消息条值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Message {
    handle: crate::widget::ctx::WidgetHandle,
    /// 隐藏持有节点（关闭后可 `Ctx::unmount` 回收实例）。
    pub root: Element,
}

enum MessageMsg {
    Text(Arc<str>),
    Close,
}

pub(crate) struct MessageWidget {
    root: Element,
    overlay: Option<OverlayHandle>,
    icon: Element,
    label: Element,
    theme: MessageTheme,
    text: Arc<str>,
    seconds: f64,
    tag: u64,
}

impl Message {
    /// 弹一条信息消息；`seconds` 后自动关闭。
    pub fn show(cx: &mut Ctx<'_>, text: impl Into<Arc<str>>, seconds: f64) -> Self {
        Self::show_with_theme(cx, MessageTheme::Info, text, seconds)
    }

    /// 弹一条带语义图标的消息。
    pub fn show_with_theme(cx: &mut Ctx<'_>, kind: MessageTheme, text: impl Into<Arc<str>>, seconds: f64) -> Self {
        let handle = cx.mount_hidden(MessageWidget::new(kind, text.into(), seconds));
        Self {
            handle,
            root: handle.root,
        }
    }

    /// 卸载用句柄。
    #[must_use]
    pub const fn handle(&self) -> crate::widget::ctx::WidgetHandle {
        self.handle
    }

    /// 手动关闭（幂等）。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        cx.tell(self.handle.id, MessageMsg::Close);
    }

    /// 换文案。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.handle.id, MessageMsg::Text(text.into()));
    }
}

impl MessageWidget {
    fn new(theme: MessageTheme, text: Arc<str>, seconds: f64) -> Self {
        Self {
            root: Element::default(),
            overlay: None,
            icon: Element::default(),
            label: Element::default(),
            theme,
            text,
            seconds: seconds.max(0.0),
            tag: 0,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let Some(overlay) = self.overlay else {
            return;
        };
        let theme = cx.theme_shared();
        let mut panel = Style::default();
        panel.layout.direction = FlexDirection::Row;
        panel.layout.align_items = AlignItems::Center;
        panel.layout.padding = Edges::new(10.0, 16.0, 10.0, 16.0);
        panel.layout.border = Edges::all(1.0);
        panel.visual.background = theme.bg(BgToken::Container);
        panel.visual.border_color = theme.border(BorderToken::Level2);
        panel.visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
        cx.set_layout(overlay.root, panel.layout);
        cx.set_visual(overlay.root, panel.visual);

        let color = match self.theme {
            MessageTheme::Info => theme.brand(Shade::Base),
            MessageTheme::Success => theme.success(Shade::Base),
            MessageTheme::Warning => theme.warning(Shade::Base),
            MessageTheme::Error => theme.error(Shade::Base),
        };
        let mut icon_visual = VisualStyle::default();
        icon_visual.color = color;
        icon_visual.pointer_events = PointerEvents::None;
        cx.set_layout(self.icon, LayoutStyle::default());
        cx.set_visual(self.icon, icon_visual);

        let mut label_visual = VisualStyle::default();
        label_visual.color = theme.text(TextToken::Primary);
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        cx.set_layout(self.label, LayoutStyle::default());
        cx.set_visual(self.label, label_visual);
    }

    fn close(&mut self, cx: &mut Ctx<'_>) {
        if let Some(overlay) = self.overlay.take() {
            cx.close_overlay(overlay);
            cx.notify_parent(MessageAction::Closed);
        }
    }
}

impl Widget for MessageWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let hidden = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        layout.display = Display::None;
        cx.set_layout(hidden, layout);
        cx.set_visual(hidden, VisualStyle::default());
        self.root = hidden;

        let overlay = cx.open_overlay(
            OverlaySpec::top_center()
                .offset_y(24.0)
                .fit_content()
                .dismiss(DismissPolicy::None),
        );
        let theme = cx.theme_shared();
        let glyph = match self.theme {
            MessageTheme::Info => Icon::InfoCircle,
            MessageTheme::Success => Icon::CheckCircle,
            MessageTheme::Warning => Icon::WarningCircle,
            MessageTheme::Error => Icon::ErrorCircle,
        };
        let icon = cx.create_child(
            overlay.root,
            NodeData::Icon {
                icon: glyph,
                size: 18.0,
            },
        );
        let label = cx.create_child(
            overlay.root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        self.icon = icon;
        self.label = label;
        self.overlay = Some(overlay);
        self.tag = overlay.key.node().to_bits();
        self.apply(cx);
        cx.wake_in(self.seconds, self.tag);
        hidden
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Timer { tag, .. } if *tag == self.tag => {
                self.close(cx);
                true
            }
            _ => false,
        }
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
        let Some(msg) = msg.downcast_ref::<MessageMsg>() else {
            return false;
        };
        match msg {
            MessageMsg::Text(text) => {
                self.text = Arc::clone(text);
                cx.set_text(self.label, Arc::clone(text));
            }
            MessageMsg::Close => self.close(cx),
        }
        true
    }
}
