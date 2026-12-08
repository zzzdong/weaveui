//! `slider` 控件。

use crate::dom::{Cursor, Element, Length, NodeData, SliderSpec};
use crate::geom::Corners;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, f64_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, ControlHeight, Shade, SizeToken, TextToken};

/// 滑块值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Slider {
    /// 根节点（就是 `Slider` 原语本身，也是拖动捕获目标）。
    pub root: Element,
    min: f64,
    max: f64,
}

super::util::impl_widget_handle!(Slider);

pub(crate) struct SliderWidget {
    root: Element,
    min: f64,
    max: f64,
    value: f64,
    thumb: f64,
}

impl Slider {
    /// 从 XML 属性创建滑块。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let min = f64_attr(attrs, "min", 0.0);
        let max = f64_attr(attrs, "max", 100.0);
        let value = f64_attr(attrs, "value", min);
        Self::build(cx, parent, min, max, value)
    }

    /// 在父节点下建一个滑块（`value` 夹到量程内）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, min: f64, max: f64, value: f64) -> Self {
        let handle = cx.mount_control(parent, SliderWidget::new(min, max, value));
        Self {
            root: handle.root,
            min,
            max,
        }
    }

    /// 当前值（原语状态是唯一真源）。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> f64 {
        cx.slider(self.root).unwrap_or(0.0)
    }

    /// 程序化写值：夹到量程后直接写原语状态。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: f64) {
        cx.set_slider(self.root, clamp_value(value, self.min, self.max));
    }
}

impl SliderWidget {
    fn new(min: f64, max: f64, value: f64) -> Self {
        Self {
            root: Element::default(),
            min,
            max,
            value: clamp_value(value, min, max),
            thumb: 16.0,
        }
    }

    fn spec(&self, cx: &Ctx<'_>) -> SliderSpec {
        let theme = cx.theme();
        SliderSpec {
            min: self.min,
            max: self.max,
            value: self.value,
            thumb_size: self.thumb,
            fill_color: theme.brand(Shade::Base),
            thumb_color: theme.text(TextToken::Anti),
            thumb_border_width: 2.0,
        }
    }

    /// 主题相关的视觉；宽度只在构造期写一次，宿主的覆盖不会被 `sync` 擦掉。
    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let background = theme.bg(BgToken::SecondaryComponent);
        cx.edit_layout(self.root, |layout| layout.height = Length::px(4.0));
        cx.edit_visual(self.root, |visual| {
            visual.background = background;
            visual.corner_radius = Corners::all(2.0);
            visual.cursor = Cursor::Pointer;
        });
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
        cx.set_layout(root, {
            let mut layout = crate::dom::LayoutStyle::default();
            layout.width = Length::px(200.0);
            layout.height = Length::px(4.0);
            layout
        });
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
impl WidgetHandle for Slider {
    fn kind(&self) -> &'static str {
        "<Slider>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.set_value(cx, value);
    }
}
