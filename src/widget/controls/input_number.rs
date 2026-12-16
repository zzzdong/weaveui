//! `input_number` 控件。
//!
//! 值住在内部 `Input` 的文本里（原语状态是唯一真源）；`min/max/step` 是构造期配置，
//! 句柄持一份用于夹值。实例只保留步进按钮的悬停态。

use std::sync::Arc;

use super::input::Input;
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, Length, NodeData, RawCommand, Style,
    TextAlign, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, f64_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, ControlHeight, FontToken, RadiusToken, Shade, SizeToken, TextToken};

/// 数字输入：`Input` + 两个步进按钮。
#[derive(Debug, Clone, Copy)]
pub struct InputNumber {
    /// 根节点。
    pub root: Element,
    field: Input,
    dec: Element,
    inc: Element,
    min: f64,
    max: f64,
    step: f64,
}

super::util::impl_widget_handle!(InputNumber);

pub(crate) struct InputNumberWidget {
    root: Element,
    field: Option<Input>,
    dec: Element,
    inc: Element,
    hovered: Option<Element>,
}

impl InputNumber {
    /// 从 XML 属性创建数字输入。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let value = f64_attr(attrs, "value", 0.0);
        let min = f64_attr(attrs, "min", 0.0);
        let max = f64_attr(attrs, "max", 100.0);
        let step = f64_attr(attrs, "step", 1.0);
        Self::build(cx, parent, value, min, max, step)
    }

    /// 在父节点下建一个数字输入（初值与步长都会夹到量程）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, value: f64, min: f64, max: f64, step: f64) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        let step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
        let handle = cx.mount_control(parent, InputNumberWidget::new());
        let root = handle.root;
        let (dec, field_root, inc) = {
            let children = cx.node(root).expect("数字输入根节点存在").child_nodes();
            (children[0], children[1], children[2])
        };
        let number = Self {
            root,
            field: Input::from_root(field_root),
            dec,
            inc,
            min,
            max,
            step,
        };
        number.write_value(cx, value);
        number
    }

    /// 当前值（从输入框文本读回）。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> f64 {
        self.field
            .value(cx)
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .unwrap_or(self.min)
    }

    /// 输入框根节点（测试 / 锚定用）。
    #[must_use]
    pub fn input_root(&self) -> Element {
        self.field.root
    }

    /// 减号按钮根节点。
    #[must_use]
    pub fn dec_root(&self) -> Element {
        self.dec
    }

    /// 加号按钮根节点。
    #[must_use]
    pub fn inc_root(&self) -> Element {
        self.inc
    }

    /// 点中的是减号。
    #[must_use]
    pub fn is_dec(&self, node: Element) -> bool {
        self.dec == node
    }

    /// 点中的是加号。
    #[must_use]
    pub fn is_inc(&self, node: Element) -> bool {
        self.inc == node
    }

    /// 这条命令是否来自本控件的输入框（`TextChanged`）。
    #[must_use]
    pub fn is_input(&self, command: &RawCommand) -> bool {
        matches!(command, RawCommand::TextChanged { key, .. } if self.field.root == *key)
    }

    /// 步进 `steps` 格（负数即减小），夹到量程。
    pub fn step(&self, cx: &mut Ctx<'_>, steps: f64) {
        let next = self.value(cx) + steps * self.step;
        self.write_value(cx, next);
    }

    /// 直接写值：夹到量程并同步输入框文本。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: f64) {
        self.write_value(cx, value);
    }

    /// 提交输入框文本：解析成功才写入；失败时保留中间态，让用户继续键入
    /// 合法数字（负号、小数点、清空等），避免把尚未构成合法值的中间输入
    /// 强行改写成 `min`。
    pub fn commit(&self, cx: &mut Ctx<'_>, text: &str) {
        if let Ok(parsed) = text.trim().parse::<f64>() {
            self.write_value(cx, parsed);
        }
        // parse 失败：什么都不做，让编辑器保留当前中间态。
    }

    fn write_value(&self, cx: &mut Ctx<'_>, value: f64) {
        let clamped = if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.min
        };
        self.field.set_value(cx, &format_number(clamped));
    }
}

impl InputNumberWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            field: None,
            dec: Element::default(),
            inc: Element::default(),
            hovered: None,
        }
    }

    fn apply_steppers(&self, cx: &mut Ctx<'_>) {
        let parts = stepper_style(cx, self.hovered == Some(self.dec));
        cx.edit_layout(self.dec, |layout| *layout = parts.layout);
        cx.edit_visual(self.dec, |visual| *visual = parts.visual);
        let parts = stepper_style(cx, self.hovered == Some(self.inc));
        cx.edit_layout(self.inc, |layout| *layout = parts.layout);
        cx.edit_visual(self.inc, |visual| *visual = parts.visual);
    }
}

impl Widget for InputNumberWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = crate::dom::LayoutStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(4.0, 4.0);
        cx.set_layout(root, layout);

        let dec = stepper(cx, root, "−");
        let field = Input::build(cx, root, "0");
        field.set_width(cx, 64.0);
        // TDesign 双侧步进的数字居中展示（.t-align-center）。
        cx.edit_visual(field.root, |visual| visual.text_align = TextAlign::Center);
        let inc = stepper(cx, root, "+");

        self.root = root;
        self.field = Some(field);
        self.dec = dec;
        self.inc = inc;
        self.apply_steppers(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.dec && event.target != self.inc {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = Some(event.target),
            UiEventKind::PointerLeave { .. } => self.hovered = None,
            _ => return EventFlow::Pass,
        }
        self.apply_steppers(cx);
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_steppers(cx);
    }
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

/// 步进按钮样式。
fn stepper_style(cx: &Ctx<'_>, hovered: bool) -> Style {
    let theme = cx.theme();
    let mut layout = crate::dom::LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.width = Length::px(28.0);
    layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
    layout.justify_content = JustifyContent::Center;
    layout.align_items = AlignItems::Center;
    layout.border = Edges::all(1.0);
    // TDesign：步进按钮常态次级组件底 + 禁用灰图标，hover 才变组件底 + 品牌图标。
    visual.background = theme.bg(if hovered {
        BgToken::ComponentHover
    } else {
        BgToken::SecondaryComponent
    });
    visual.border_color = if hovered {
        theme.brand(Shade::Hover)
    } else {
        theme.border(BorderToken::Level2)
    };
    visual.color = if hovered {
        theme.brand(Shade::Base)
    } else {
        theme.text(TextToken::Disabled)
    };
    visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
    visual.cursor = Cursor::Pointer;
    Style { layout, visual }
}

/// 步进按钮：小方块 + 居中符号。
fn stepper(cx: &mut Ctx<'_>, parent: Element, glyph: &str) -> Element {
    let button = cx.create_child(parent, NodeData::Div);
    let parts = stepper_style(cx, false);
    cx.set_layout(button, parts.layout);
    cx.set_visual(button, parts.visual);

    let mut text_visual = VisualStyle::default();
    text_visual.inherit_color = true;
    text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
    let label = cx.create_child(
        button,
        NodeData::Text {
            content: Arc::from(glyph),
            font: font_spec(cx.theme().font(FontToken::BodyMedium)),
        },
    );
    cx.set_layout(label, crate::dom::LayoutStyle::default());
    cx.set_visual(label, text_visual);
    button
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for InputNumber {
    fn kind(&self) -> &'static str {
        "<InputNumber>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.set_value(cx, value);
    }
    fn is_text_input(&self, key: Element) -> bool {
        self.input_root() == key
    }
    fn step_from_click(&self, cx: &mut Ctx<'_>, key: Element) -> Option<String> {
        if self.is_inc(key) {
            self.step(cx, 1.0);
            Some(self.value(cx).to_string())
        } else if self.is_dec(key) {
            self.step(cx, -1.0);
            Some(self.value(cx).to_string())
        } else {
            None
        }
    }
}
