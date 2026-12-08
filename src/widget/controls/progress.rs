//! `progress` 控件。

use super::util::clamp_ratio;
use crate::dom::{Element, FlexDirection, Length, NodeData};
use crate::geom::Corners;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, f64_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, RadiusToken, Shade};

/// 进度条值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    /// 根节点。
    pub root: Element,
    fill: Element,
    rest: Element,
}

super::util::impl_widget_handle!(Progress);

pub(crate) struct ProgressWidget {
    root: Element,
    fill: Element,
    rest: Element,
}

impl Progress {
    /// 从 XML 属性创建进度条。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let value = f64_attr(attrs, "value", 0.0);
        Self::build(cx, parent, value)
    }

    /// 在父节点下建一个进度条（`value` 夹到 `0..=1`）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, value: f64) -> Self {
        let handle = cx.mount_control(parent, ProgressWidget::new());
        let (fill, rest) = {
            let children = cx.node(handle.root).expect("进度条根节点存在").child_nodes();
            (children[0], children[1])
        };
        let progress = Self {
            root: handle.root,
            fill,
            rest,
        };
        progress.write_value(cx, clamp_ratio(value));
        progress
    }

    /// 填充段节点（测试 / 诊断用）。
    #[must_use]
    pub fn fill_root(&self) -> Element {
        self.fill
    }

    /// 当前比例（`flex_grow` 是唯一真源）。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> f64 {
        cx.node(self.fill).map_or(0.0, |node| node.style().layout.flex_grow)
    }

    /// 改比例：直接写两段的弹性系数。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: f64) {
        self.write_value(cx, clamp_ratio(value));
    }

    fn write_value(&self, cx: &mut Ctx<'_>, value: f64) {
        cx.edit_layout(self.fill, |layout| layout.flex_grow = value);
        cx.edit_layout(self.rest, |layout| layout.flex_grow = 1.0 - value);
    }
}

impl ProgressWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            fill: Element::default(),
            rest: Element::default(),
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let track = theme.bg(BgToken::Component);
        let fill = theme.brand(Shade::Base);
        let radius = theme.radius(RadiusToken::Round);
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.height = Length::px(6.0);
        });
        cx.edit_visual(self.root, |visual| {
            visual.background = track;
            visual.corner_radius = Corners::all(3.0);
        });
        cx.edit_visual(self.fill, |visual| {
            visual.background = fill;
            visual.corner_radius = Corners::all(radius);
        });
        cx.edit_visual(self.rest, |visual| {
            visual.background = track;
            visual.corner_radius = Corners::all(radius);
        });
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
impl WidgetHandle for Progress {
    fn kind(&self) -> &'static str {
        "<Progress>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.set_value(cx, value);
    }
}
