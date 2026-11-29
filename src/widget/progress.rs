//! `progress` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, Shade};
use super::util::clamp_ratio;
use crate::dom::{Element, FlexDirection, Length, NodeData, Style};
use crate::geom::Corners;

/// 进度条：填充段与剩余段按 `flex_grow` 比例分宽，容器变化时自动跟随。
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    /// 根节点。
    pub root: Element,
    fill: Element,
    rest: Element,
    value: f64,
}

impl Progress {
    /// 在父节点下建一个进度条（`value` 夹到 `0..=1`）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, value: f64) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut track = Style::default();
        track.layout.direction = FlexDirection::Row;
        track.layout.height = Length::px(6.0);
        track.visual.background = theme.bg(BgToken::Component);
        track.visual.corner_radius = Corners::all(3.0);
        {
            let parts = track;
            cx.set_layout(root, parts.layout);
            cx.set_visual(root, parts.visual);
        }

        let fill = cx.create_child(root, NodeData::Div);
        let rest = cx.create_child(root, NodeData::Div);
        let progress = Self {
            root,
            fill,
            rest,
            value: clamp_ratio(value),
        };
        progress.apply(cx);
        progress
    }

    /// 当前比例。
    #[must_use]
    pub fn value(&self) -> f64 {
        self.value
    }

    /// 改比例（只重写两段的 `flex_grow`）。
    pub fn set_value(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.value = clamp_ratio(value);
        self.apply(cx);
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut fill = Style::default();
        fill.layout.flex_grow = self.value;
        fill.visual.background = theme.brand(Shade::Base);
        fill.visual.corner_radius = Corners::all(theme.radius(super::theme::RadiusToken::Round));
        {
            let parts = fill;
            cx.set_layout(self.fill, parts.layout);
            cx.set_visual(self.fill, parts.visual);
        }

        let mut rest = Style::default();
        rest.layout.flex_grow = 1.0 - self.value;
        rest.visual.background = theme.bg(super::theme::BgToken::Component);
        rest.visual.corner_radius = Corners::all(theme.radius(super::theme::RadiusToken::Round));
        {
            let parts = rest;
            cx.set_layout(self.rest, parts.layout);
            cx.set_visual(self.rest, parts.visual);
        }
    }
}
