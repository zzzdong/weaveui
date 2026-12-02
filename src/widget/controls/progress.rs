//! `progress` 控件。

use std::any::Any;

use super::util::clamp_ratio;
use crate::dom::{Element, FlexDirection, Length, NodeData, Style, WidgetId};
use crate::geom::Corners;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, Shade};

/// 进度条值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    fill: Element,
}

enum ProgressMsg {
    Value(f64),
}

pub(crate) struct ProgressWidget {
    root: Element,
    fill: Element,
    rest: Element,
    value: f64,
}

impl Progress {
    /// 在父节点下建一个进度条（`value` 夹到 `0..=1`）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, value: f64) -> Self {
        let handle = cx.mount_control(parent, ProgressWidget::new(value));
        let root = handle.root;
        let children = cx.node(root).expect("进度条根节点存在").child_nodes();
        Self {
            id: handle.id,
            root,
            fill: children[0],
        }
    }

    /// 填充段节点（测试 / 诊断用）。
    #[must_use]
    pub fn fill_root(&self) -> Element {
        self.fill
    }

    /// 当前比例。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> f64 {
        cx.node(self.fill).map_or(0.0, |node| node.style().layout.flex_grow)
    }

    /// 改比例。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: f64) {
        cx.tell(self.id, ProgressMsg::Value(value));
    }
}

impl ProgressWidget {
    fn new(value: f64) -> Self {
        Self {
            root: Element::default(),
            fill: Element::default(),
            rest: Element::default(),
            value: clamp_ratio(value),
        }
    }

    fn apply_track(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut track = Style::default();
        track.layout.direction = FlexDirection::Row;
        track.layout.height = Length::px(6.0);
        track.visual.background = theme.bg(BgToken::Component);
        track.visual.corner_radius = Corners::all(3.0);
        cx.set_layout(self.root, track.layout);
        cx.set_visual(self.root, track.visual);
    }

    fn apply_value(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut fill = Style::default();
        fill.layout.flex_grow = self.value;
        fill.visual.background = theme.brand(Shade::Base);
        fill.visual.corner_radius = Corners::all(theme.radius(crate::widget::theme::RadiusToken::Round));
        cx.set_layout(self.fill, fill.layout);
        cx.set_visual(self.fill, fill.visual);

        let mut rest = Style::default();
        rest.layout.flex_grow = 1.0 - self.value;
        rest.visual.background = theme.bg(BgToken::Component);
        rest.visual.corner_radius = Corners::all(theme.radius(crate::widget::theme::RadiusToken::Round));
        cx.set_layout(self.rest, rest.layout);
        cx.set_visual(self.rest, rest.visual);
    }
}

impl Widget for ProgressWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let fill = cx.create_child(root, NodeData::Div);
        let rest = cx.create_child(root, NodeData::Div);
        self.root = root;
        self.fill = fill;
        self.rest = rest;
        self.apply_track(cx);
        self.apply_value(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_track(cx);
        self.apply_value(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(ProgressMsg::Value(value)) = msg.downcast_ref::<ProgressMsg>() else {
            return false;
        };
        self.value = clamp_ratio(*value);
        self.apply_value(cx);
        true
    }
}
