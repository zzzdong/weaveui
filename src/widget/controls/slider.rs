//! `slider` 控件。

use crate::dom::{Cursor, Element, LayoutStyle, Length, NodeData, SliderSpec, VisualStyle, WidgetId};
use crate::geom::Corners;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, ControlHeight, SizeToken, TextToken};
use std::any::Any;

/// 滑块值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Slider {
    id: WidgetId,
    /// 根节点（就是 `Slider` 原语本身，也是拖动捕获目标）。
    pub root: Element,
}

enum SliderMsg {
    Value(f64),
}

pub(crate) struct SliderWidget {
    root: Element,
    min: f64,
    max: f64,
    value: f64,
    thumb: f64,
}

impl Slider {
    /// 在父节点下建一个滑块（`value` 夹到量程内）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, min: f64, max: f64, value: f64) -> Self {
        let handle = cx.mount_control(parent, SliderWidget::new(min, max, value));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 当前值。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> f64 {
        cx.slider(self.root).unwrap_or(0.0)
    }

    /// 程序化写值。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: f64) {
        cx.tell(self.id, SliderMsg::Value(value));
    }
}

impl SliderWidget {
    fn new(min: f64, max: f64, value: f64) -> Self {
        let thumb = 16.0;
        Self {
            root: Element::default(),
            min,
            max,
            value: clamp_value(value, min, max),
            thumb,
        }
    }

    fn spec(&self, cx: &Ctx<'_>) -> SliderSpec {
        let theme = cx.theme();
        SliderSpec {
            min: self.min,
            max: self.max,
            value: self.value,
            thumb_size: self.thumb,
            fill_color: theme.brand(crate::widget::theme::Shade::Base),
            thumb_color: theme.text(TextToken::Anti),
            thumb_border_width: 2.0,
        }
    }

    fn apply_root(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(200.0);
        layout.height = Length::px(4.0);
        visual.background = theme.bg(BgToken::SecondaryComponent);
        visual.corner_radius = Corners::all(2.0);
        visual.cursor = Cursor::Pointer;
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
    }
}

fn clamp_value(value: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min.min(max), max.max(min))
    } else {
        min
    }
}

impl Widget for SliderWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.thumb = cx.theme().px(SizeToken::Comp(ControlHeight::Xxxs));
        let spec = self.spec(cx);
        let root = cx.create(NodeData::Slider(spec));
        self.root = root;
        self.apply_root(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_root(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(SliderMsg::Value(value)) = msg.downcast_ref::<SliderMsg>() else {
            return false;
        };
        self.value = clamp_value(*value, self.min, self.max);
        cx.set_slider(self.root, self.value);
        true
    }
}
