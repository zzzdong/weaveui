//! `input_number` 控件。

use super::text_field::TextField;
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData, RawCommand,
    Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, ControlHeight, FontToken, RadiusToken, Shade, SizeToken, TextToken};
use std::any::Any;
use std::sync::Arc;

/// 数字输入：`TextField` + 两个步进按钮。
#[derive(Debug, Clone, Copy)]
pub struct InputNumber {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    field: TextField,
    dec: Element,
    inc: Element,
    min: f64,
}

enum InputNumberMsg {
    Value(f64),
    Step(f64),
    Commit(Arc<str>),
}

pub(crate) struct InputNumberWidget {
    root: Element,
    field: Option<TextField>,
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
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        let step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
        let handle = cx.mount_control(parent, InputNumberWidget::new(value, min, max, step));
        let root = handle.root;
        let (dec, inc, field_root) = {
            let node = cx.node(root).expect("数字输入根节点存在");
            let children = node.child_nodes();
            (children[0], children[2], children[1])
        };
        Self {
            id: handle.id,
            root,
            field: TextField::from_root(field_root),
            dec,
            inc,
            min,
        }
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
        cx.tell(self.id, InputNumberMsg::Step(steps));
    }

    /// 直接写值：夹到量程并同步输入框文本。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: f64) {
        cx.tell(self.id, InputNumberMsg::Value(value));
    }

    /// 提交输入框文本：解析失败时保持原值（只把文本改回当前值）。
    pub fn commit(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.tell(self.id, InputNumberMsg::Commit(Arc::from(text)));
    }
}

impl InputNumberWidget {
    fn new(value: f64, min: f64, max: f64, step: f64) -> Self {
        Self {
            root: Element::default(),
            field: None,
            dec: Element::default(),
            inc: Element::default(),
            value: value.clamp(min, max),
            min,
            max,
            step,
            hovered: None,
        }
    }

    fn set_value(&mut self, cx: &mut Ctx<'_>, value: f64) {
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

    fn write_text(&self, cx: &mut Ctx<'_>) {
        if let Some(field) = self.field {
            field.set_value(cx, &format_number(self.value));
        }
    }

    fn apply_steppers(&self, cx: &mut Ctx<'_>) {
        let parts = stepper_style(cx, self.hovered == Some(self.dec));
        cx.set_layout(self.dec, parts.layout);
        cx.set_visual(self.dec, parts.visual);
        let parts = stepper_style(cx, self.hovered == Some(self.inc));
        cx.set_layout(self.inc, parts.layout);
        cx.set_visual(self.inc, parts.visual);
    }
}

impl Widget for InputNumberWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(4.0, 4.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, VisualStyle::default());

        let dec = stepper(cx, root, "−");
        let field = TextField::build(cx, root, "0");
        field.set_width(cx, 64.0);
        let inc = stepper(cx, root, "+");

        self.root = root;
        self.field = Some(field);
        self.dec = dec;
        self.inc = inc;
        self.apply_steppers(cx);
        self.write_text(cx);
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

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<InputNumberMsg>() else {
            return false;
        };
        match msg {
            InputNumberMsg::Value(value) => self.set_value(cx, *value),
            InputNumberMsg::Step(steps) => self.set_value(cx, self.value + steps * self.step),
            InputNumberMsg::Commit(text) => match text.trim().parse::<f64>() {
                Ok(parsed) => self.set_value(cx, parsed),
                Err(_) => self.write_text(cx),
            },
        }
        true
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
    cx.set_layout(label, LayoutStyle::default());
    cx.set_visual(label, text_visual);
    button
}
