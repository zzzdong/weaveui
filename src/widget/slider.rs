//! `slider` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, ControlHeight, Shade, SizeToken, TextToken};
use crate::dom::{Cursor, Element, LayoutStyle, Length, NodeData, VisualStyle};
use crate::geom::Corners;

/// 滑块：单节点原语，轨道与把手由绘制层按 `SliderSpec` + `SliderState` 画。
#[derive(Debug, Clone, Copy)]
pub struct Slider {
    /// 根节点（就是 `Slider` 原语本身，也是拖动捕获目标）。
    pub root: Element,
}

impl Slider {
    /// 在父节点下建一个滑块（`value` 夹到量程内）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, min: f64, max: f64, value: f64) -> Self {
        let theme = cx.theme_shared();
        let thumb = theme.px(SizeToken::Comp(ControlHeight::Xxxs));
        let spec = crate::dom::SliderSpec {
            min,
            max,
            value: if value.is_finite() {
                value.clamp(min.min(max), max.max(min))
            } else {
                min
            },
            thumb_size: thumb,
            fill_color: theme.brand(Shade::Base),
            thumb_color: theme.text(TextToken::Anti),
            thumb_border_width: 2.0,
        };
        let root = cx.create_child(parent, NodeData::Slider(spec));

        let mut layout = LayoutStyle::default();

        let mut visual = VisualStyle::default();
        layout.width = Length::px(200.0);
        layout.height = Length::px(4.0);
        visual.background = theme.bg(BgToken::SecondaryComponent);
        visual.corner_radius = Corners::all(2.0);
        visual.cursor = Cursor::Pointer;
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root }
    }

    /// 当前值。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> f64 {
        cx.slider(self.root).unwrap_or(0.0)
    }

    /// 程序化写值。
    pub fn set_value(&mut self, cx: &mut Ctx<'_>, value: f64) {
        cx.set_slider(self.root, value);
    }
}
