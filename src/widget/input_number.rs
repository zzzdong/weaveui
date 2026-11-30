//! `input_number` 控件。

use super::ctx::Ctx;
use super::text_field::TextField;
use super::theme::{BgToken, BorderToken, ControlHeight, FontToken, RadiusToken, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData, RawCommand,
    Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges, Size};
use std::sync::Arc;

/// 数字输入：`TextField` + 两个步进按钮，值由宿主在命令里维护。
///
/// 这是"控件组合"的样板：没有新原语，只是把 [`TextField`] 与两个小按钮组装起来，
/// 并把 `TextChanged` / 点击统一翻译成 `f64`。
pub struct InputNumber {
    /// 根节点。
    pub root: Element,
    field: TextField,
    dec: Element,
    inc: Element,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    hovered: Option<Element>,
}

impl InputNumber {
    /// 在父节点下建一个数字输入（初值与步长都会夹到量程）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, value: f64, min: f64, max: f64, step: f64) -> Self {
        // 与 SliderSpec::range 同一口径：反向量程按升序处理，否则 f64::clamp 会 panic。
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        let step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(4.0, 4.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let dec = stepper(cx, root, "−");
        let mut field = TextField::build(cx, root, "0");
        field.set_width(cx, 64.0);
        let inc = stepper(cx, root, "+");

        let number = Self {
            root,
            field,
            dec,
            inc,
            value: value.clamp(min, max),
            min,
            max,
            step,
            hovered: None,
        };
        number.write_text(cx);
        number
    }

    /// 当前值。
    #[must_use]
    pub fn value(&self) -> f64 {
        self.value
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

    /// 点中的是减号 / 加号。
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
    pub fn step(&mut self, cx: &mut Ctx<'_>, steps: f64) {
        self.set_value(cx, self.value + steps * self.step);
    }

    /// 直接写值：夹到量程并同步输入框文本。
    pub fn set_value(&mut self, cx: &mut Ctx<'_>, value: f64) {
        let clamped = if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.min
        };
        if clamped == self.value {
            return;
        }
        self.value = clamped;
        self.write_text(cx);
    }

    /// 提交输入框文本：解析失败时保持原值（只把文本改回当前值）。
    pub fn commit(&mut self, cx: &mut Ctx<'_>, text: &str) {
        match text.trim().parse::<f64>() {
            Ok(parsed) => self.set_value(cx, parsed),
            Err(_) => self.write_text(cx),
        }
    }

    fn write_text(&self, cx: &mut Ctx<'_>) {
        let text = format_number(self.value);
        cx.set_value(self.field.root, &text);
    }

    fn apply_steppers(&self, cx: &mut Ctx<'_>) {
        {
            let parts = stepper_style(cx, self.hovered == Some(self.dec));
            cx.set_layout(self.dec, parts.layout);
            cx.set_visual(self.dec, parts.visual);
        }
        {
            let parts = stepper_style(cx, self.hovered == Some(self.inc));
            cx.set_layout(self.inc, parts.layout);
            cx.set_visual(self.inc, parts.visual);
        }
    }

    /// 处理节点级指针事件：输入框与步进按钮分别转发。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target == self.field.root {
            return self.field.on_event(event, cx);
        }
        if event.target == self.dec || event.target == self.inc {
            match &event.kind {
                UiEventKind::PointerEnter { .. } => self.hovered = Some(event.target),
                UiEventKind::PointerLeave { .. } => self.hovered = None,
                _ => return EventFlow::Pass,
            }
            self.apply_steppers(cx);
            return EventFlow::Handled;
        }
        EventFlow::Pass
    }

    /// 从当前主题重建样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.field.sync(cx);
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
    let mut layout = LayoutStyle::default();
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
    {
        let parts = stepper_style(cx, false);
        cx.set_layout(button, parts.layout);
        cx.set_visual(button, parts.visual);
    }

    let text_layout = LayoutStyle::default();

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
    cx.set_layout(label, text_layout);
    cx.set_visual(label, text_visual.clone());
    button
}
