//! `message` 控件。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, DismissPolicy, Display, Element, FlexDirection, Icon, LayoutStyle, NodeData, OverlaySpec,
    PointerEvents, RawCommand, TextVerticalAnchor,
};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget, WidgetHandle};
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

/// 消息的跨帧零件：浮层句柄与两个内容节点，句柄与实例共用。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct MessageState {
    overlay: Option<OverlayHandle>,
    icon: Element,
    label: Element,
}

/// 消息条值句柄。
#[derive(Debug, Clone)]
pub struct Message {
    /// 隐藏持有节点（关闭后可 `Ctx::unmount` 回收实例）。
    pub root: Element,
    state: Rc<Cell<MessageState>>,
}

pub(crate) struct MessageWidget {
    root: Element,
    theme: MessageTheme,
    text: Arc<str>,
    seconds: f64,
    tag: u64,
    state: Rc<Cell<MessageState>>,
}

impl Message {
    /// 弹一条信息消息；`seconds` 后自动关闭。
    pub fn show(cx: &mut Ctx<'_>, text: impl Into<Arc<str>>, seconds: f64) -> Self {
        Self::show_with_theme(cx, MessageTheme::Info, text, seconds)
    }

    /// 弹一条带语义图标的消息。
    pub fn show_with_theme(cx: &mut Ctx<'_>, kind: MessageTheme, text: impl Into<Arc<str>>, seconds: f64) -> Self {
        let state = Rc::new(Cell::new(MessageState::default()));
        let handle = cx.mount_hidden(MessageWidget::new(kind, text.into(), seconds, Rc::clone(&state)));
        Self {
            root: handle.root,
            state,
        }
    }

    /// 卸载用句柄。
    #[must_use]
    pub fn handle(&self, cx: &Ctx<'_>) -> WidgetHandle {
        cx.handle_of(self.root)
    }

    /// 手动关闭（幂等）：直接卸载实例，浮层随归属级联关闭。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        let handle = cx.handle_of(self.root);
        cx.unmount(handle);
    }

    /// 换文案：直接写内容节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        let label = self.state.get().label;
        if label != Element::default() {
            cx.set_text(label, text);
        }
    }
}

impl MessageWidget {
    fn new(theme: MessageTheme, text: Arc<str>, seconds: f64, state: Rc<Cell<MessageState>>) -> Self {
        Self {
            root: Element::default(),
            theme,
            text,
            seconds: seconds.max(0.0),
            tag: 0,
            state,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let state = self.state.get();
        let Some(overlay) = state.overlay else {
            return;
        };
        let theme = cx.theme_shared();
        let background = theme.bg(BgToken::Container);
        let border = theme.border(BorderToken::Level2);
        let radius = theme.radius(RadiusToken::Medium);
        cx.edit_layout(overlay.root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.padding = Edges::new(10.0, 16.0, 10.0, 16.0);
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(overlay.root, |visual| {
            visual.background = background;
            visual.border_color = border;
            visual.corner_radius = Corners::all(radius);
        });

        let color = match self.theme {
            MessageTheme::Info => theme.brand(Shade::Base),
            MessageTheme::Success => theme.success(Shade::Base),
            MessageTheme::Warning => theme.warning(Shade::Base),
            MessageTheme::Error => theme.error(Shade::Base),
        };
        cx.edit_visual(state.icon, |visual| {
            visual.color = color;
            visual.pointer_events = PointerEvents::None;
        });
        let text_color = theme.text(TextToken::Primary);
        cx.edit_visual(state.label, |visual| {
            visual.color = text_color;
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        });
    }

    fn close(&mut self, cx: &mut Ctx<'_>) {
        let mut state = self.state.get();
        if let Some(overlay) = state.overlay.take() {
            self.state.set(state);
            cx.close_overlay(overlay);
            cx.notify_parent(MessageAction::Closed);
        }
    }
}

impl Widget for MessageWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let hidden = cx.create(NodeData::Div);
        cx.edit_layout(hidden, |layout| layout.display = Display::None);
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
        cx.set_layout(icon, LayoutStyle::default());
        cx.set_layout(label, LayoutStyle::default());
        let mut state = self.state.get();
        state.overlay = Some(overlay);
        state.icon = icon;
        state.label = label;
        self.state.set(state);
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
}
