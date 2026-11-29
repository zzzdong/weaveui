//! `switch` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, ControlHeight, Shade, SizeToken, TextToken};
use crate::dom::{Cursor, Element, EventFlow, Length, NodeData, PointerEvents, Style, UiEvent, UiEventKind};
use crate::geom::Corners;

/// 开关：滑块是绝对定位子节点，位置随打开态在写入点改变。
#[derive(Debug, Clone, Copy)]
pub struct Switch {
    /// 根节点（点击目标）。
    pub root: Element,
    thumb: Element,
    on: bool,
    width: f64,
    handle: f64,
    hovered: bool,
}

impl Switch {
    /// 在父节点下建一个开关。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, on: bool) -> Self {
        let theme = cx.theme_shared();
        let height = theme.px(SizeToken::Comp(ControlHeight::Xxs));
        let width = (height / 0.618).round();
        let handle = height - 4.0;

        let root = cx.create_child(parent, NodeData::Div);
        let thumb = cx.create_child(root, NodeData::Div);

        let switch = Self {
            root,
            thumb,
            on,
            width,
            handle,
            hovered: false,
        };
        switch.apply(cx);
        switch
    }

    /// 是否打开。
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// 反选。
    pub fn toggle(&mut self, cx: &mut Ctx<'_>) {
        self.set_on(cx, !self.on);
    }

    /// 写入打开态。
    pub fn set_on(&mut self, cx: &mut Ctx<'_>, on: bool) {
        self.on = on;
        self.apply(cx);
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
        {
            let parts = track;
            cx.set_layout(self.root, parts.layout);
            cx.set_visual(self.root, parts.visual);
        }

        let mut thumb = Style::default();
        thumb.layout.position = crate::dom::PositionType::Absolute;
        thumb.layout.inset.top = 2.0;
        thumb.layout.inset.left = if self.on { self.width - self.handle - 2.0 } else { 2.0 };
        thumb.layout.width = Length::px(self.handle);
        thumb.layout.height = Length::px(self.handle);
        thumb.visual.corner_radius = Corners::all(self.handle / 2.0);
        thumb.visual.background = theme.text(TextToken::Anti);
        thumb.visual.pointer_events = PointerEvents::None;
        {
            let parts = thumb;
            cx.set_layout(self.thumb, parts.layout);
            cx.set_visual(self.thumb, parts.visual);
        }
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            _ => return EventFlow::Pass,
        }
        self.apply(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }
}
