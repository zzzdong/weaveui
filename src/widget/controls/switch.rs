//! `switch` 控件。

use crate::dom::{Cursor, Element, EventFlow, Length, NodeData, PointerEvents, Style, UiEvent, UiEventKind, WidgetId};
use crate::geom::Corners;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, ControlHeight, Shade, SizeToken, TextToken};
use std::any::Any;

/// 开关值句柄：打开状态由宿主持有。
#[derive(Debug, Clone, Copy)]
pub struct Switch {
    id: WidgetId,
    /// 根节点（点击目标）。
    pub root: Element,
}

enum SwitchMsg {
    On(bool),
}

pub(crate) struct SwitchWidget {
    root: Element,
    thumb: Element,
    on: bool,
    width: f64,
    handle: f64,
    hovered: bool,
}

impl Switch {
    /// 在父节点下建一个开关。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, on: bool) -> Self {
        let handle = cx.mount_control(parent, SwitchWidget::new(on));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 写入打开态。
    pub fn set_on(&self, cx: &mut Ctx<'_>, on: bool) {
        cx.tell(self.id, SwitchMsg::On(on));
    }
}

impl SwitchWidget {
    fn new(on: bool) -> Self {
        Self {
            root: Element::default(),
            thumb: Element::default(),
            on,
            width: 0.0,
            handle: 0.0,
            hovered: false,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let height = self.handle + 4.0;

        let mut track = Style::default();
        track.layout.width = Length::px(self.width);
        track.layout.height = Length::px(height);
        track.visual.corner_radius = Corners::all(height / 2.0);
        track.visual.cursor = Cursor::Pointer;
        track.visual.background = match (self.on, self.hovered) {
            (true, true) => theme.brand(Shade::Hover),
            (true, false) => theme.brand(Shade::Base),
            (false, true) => theme.gray(5),
            (false, false) => theme.bg(BgToken::SecondaryComponent),
        };
        cx.set_layout(self.root, track.layout);
        cx.set_visual(self.root, track.visual);

        let mut thumb = Style::default();
        thumb.layout.position = crate::dom::PositionType::Absolute;
        thumb.layout.inset.top = 2.0;
        thumb.layout.inset.left = if self.on { self.width - self.handle - 2.0 } else { 2.0 };
        thumb.layout.width = Length::px(self.handle);
        thumb.layout.height = Length::px(self.handle);
        thumb.visual.corner_radius = Corners::all(self.handle / 2.0);
        thumb.visual.background = theme.text(TextToken::Anti);
        thumb.visual.pointer_events = PointerEvents::None;
        cx.set_layout(self.thumb, thumb.layout);
        cx.set_visual(self.thumb, thumb.visual);
    }
}

impl Widget for SwitchWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let height = theme.px(SizeToken::Comp(ControlHeight::Xxs));
        self.width = (height / 0.618).round();
        self.handle = height - 4.0;

        let root = cx.create(NodeData::Div);
        let thumb = cx.create_child(root, NodeData::Div);
        self.root = root;
        self.thumb = thumb;
        self.apply(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            _ => return EventFlow::Pass,
        }
        self.apply(cx);
        EventFlow::Pass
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
        let Some(SwitchMsg::On(on)) = msg.downcast_ref::<SwitchMsg>() else {
            return false;
        };
        if self.on != *on {
            self.on = *on;
            self.apply(cx);
        }
        true
    }
}
