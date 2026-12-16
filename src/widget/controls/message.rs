//! `message` 控件。

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, DismissPolicy, Display, Element, FlexDirection, Icon, LayoutStyle, NodeData, OverlaySpec,
    PointerEvents, RawCommand, TextVerticalAnchor, WidgetId,
};
use crate::geom::{Corners, Edges, Size};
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

    /// 宿主内部入口：把消息挂成 `owner` 的逻辑子级，DOM 持有根放在 `parent` 下。
    ///
    /// 这样 `MessageAction::Closed` 会回投给 `owner`（通常是 [`MessageHost`]），
    /// 由宿主的 `on_child_action` 统一回收，而不是散落在业务组件里。
    pub(crate) fn spawn_under(
        cx: &mut Ctx<'_>,
        parent: Element,
        owner: WidgetId,
        kind: MessageTheme,
        text: Arc<str>,
        seconds: f64,
    ) -> Self {
        let state = Rc::new(Cell::new(MessageState::default()));
        let handle = cx.mount_hidden_under(
            parent,
            owner,
            MessageWidget::new(kind, text, seconds, Rc::clone(&state)),
        );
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

/// 消息宿主：统一管理同屏多条 [`Message`] 的显示与回收。
///
/// 挂载一次后，业务组件只调用 [`MessageHost::show`]；每条消息的逻辑父级都是这个
/// 宿主实例，因此 `MessageAction::Closed` 回来时由宿主自己按 `from` 精确回收，
/// 业务组件不再需要维护 `Vec<Message>` 或转发关闭动作。
#[derive(Debug, Clone)]
pub struct MessageHost {
    handle: WidgetHandle,
    active: Rc<RefCell<Vec<Message>>>,
}

pub(crate) struct MessageHostWidget {
    active: Rc<RefCell<Vec<Message>>>,
}

/// 手工 `Message::close` 不经过宿主的 `Closed` 动作；按 DOM 根是否已卸载回收槽位。
fn prune_messages(cx: &Ctx<'_>, active: &Rc<RefCell<Vec<Message>>>) {
    active.borrow_mut().retain(|message| cx.node(message.root).is_some());
}

impl MessageHost {
    /// 在 `parent` 下挂一个隐藏宿主实例（不占布局）。
    #[must_use]
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let active = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.mount_hidden_under(
            parent,
            cx.widget_id(),
            MessageHostWidget {
                active: Rc::clone(&active),
            },
        );
        Self { handle, active }
    }

    /// 弹一条信息消息；同屏多条由布局层自动纵向堆叠。
    pub fn show(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>, seconds: f64) {
        self.show_with_theme(cx, MessageTheme::Info, text, seconds);
    }

    /// 弹一条带语义图标的消息。
    pub fn show_with_theme(&self, cx: &mut Ctx<'_>, theme: MessageTheme, text: impl Into<Arc<str>>, seconds: f64) {
        prune_messages(cx, &self.active);
        let message = Message::spawn_under(cx, self.handle.root, self.handle.id, theme, text.into(), seconds);
        self.active.borrow_mut().push(message);
    }
}

impl Widget for MessageHostWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        cx.create(NodeData::Div)
    }

    fn on_child_action(&mut self, from: WidgetId, action: &mut dyn std::any::Any, cx: &mut Ctx<'_>) -> bool {
        if action.downcast_ref::<MessageAction>().is_none() {
            return false;
        }
        let index = self
            .active
            .borrow()
            .iter()
            .position(|message| message.handle(cx).id == from);
        if let Some(index) = index {
            let message = self.active.borrow_mut().remove(index);
            cx.unmount(message.handle(cx));
        }
        true
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        prune_messages(cx, &self.active);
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
            // 图标与正文留出呼吸感；没有 gap 时两者会贴在一起。
            layout.gap = Size::new(8.0, 0.0);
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
        // Message 用填充版图标：小尺寸下“i / !”的点是白色镂空，比描边版的
        // 细点清晰得多，也与 TDesign Message 的默认外观一致。
        let glyph = match self.theme {
            MessageTheme::Info => Icon::named("info-circle-filled"),
            MessageTheme::Success => Icon::named("check-circle-filled"),
            MessageTheme::Warning => Icon::named("error-triangle-filled"),
            MessageTheme::Error => Icon::named("error-circle-filled"),
        };
        let icon = cx.create_child(
            overlay.root,
            NodeData::Icon {
                icon: glyph,
                size: 20.0,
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
