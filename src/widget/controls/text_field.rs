//! `text_field` 控件。

use super::util::font_spec;
use crate::dom::{
    Cursor, Element, EventFlow, LayoutStyle, Length, NodeData, PointerEvents, Style, UiEvent, UiEventKind, VisualStyle,
    WidgetId,
};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ColorToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Ramp, Shade, SizeToken,
    TextToken,
};
use std::any::Any;
use std::sync::Arc;

/// 单行输入框值句柄。
#[derive(Debug, Clone, Copy)]
pub struct TextField {
    id: WidgetId,
    /// 根节点（就是 `TextInput` 本身）。
    pub root: Element,
}

enum TextFieldMsg {
    Value(Arc<str>),
    Secure(bool),
    Width(f64),
    Disabled(bool),
}

pub(crate) struct TextFieldWidget {
    root: Element,
    placeholder: Arc<str>,
    disabled: bool,
    hovered: bool,
    focused: bool,
    width: Option<f64>,
    secure: bool,
}

impl TextField {
    /// 在父节点下建一个单行输入框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, placeholder: &str) -> Self {
        let handle = cx.mount_control(parent, TextFieldWidget::new(Arc::from(placeholder)));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 由根节点重建只读句柄（组合控件读回用）。
    pub(crate) fn from_root(root: Element) -> Self {
        Self {
            id: WidgetId::null(),
            root,
        }
    }

    /// 当前文本。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> String {
        cx.value(self.root).unwrap_or_default()
    }

    /// 程序化写文本。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: &str) {
        cx.tell(self.id, TextFieldMsg::Value(Arc::from(value)));
    }

    /// 切换密码模式：绘制期用圆点掩码，编辑真值仍是原文。
    pub fn set_secure(&self, cx: &mut Ctx<'_>, secure: bool) {
        cx.tell(self.id, TextFieldMsg::Secure(secure));
    }

    /// 改宽度（保留其余样式）。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.tell(self.id, TextFieldMsg::Width(width));
    }

    /// 禁用。
    pub fn set_disabled(&self, cx: &mut Ctx<'_>, disabled: bool) {
        cx.tell(self.id, TextFieldMsg::Disabled(disabled));
    }
}

impl TextFieldWidget {
    fn new(placeholder: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            placeholder,
            disabled: false,
            hovered: false,
            focused: false,
            width: None,
            secure: false,
        }
    }

    fn style(&self, cx: &Ctx<'_>) -> Style {
        let theme = cx.theme();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        layout.border = Edges::all(1.0);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        if self.disabled {
            visual.pointer_events = PointerEvents::None;
            visual.cursor = Cursor::NotAllowed;
            visual.background = theme.bg(BgToken::ComponentDisabled);
            visual.border_color = theme.border(BorderToken::Level2);
            visual.color = theme.text(TextToken::Disabled);
        } else {
            visual.background = theme.bg(BgToken::SpecialComponent);
            visual.color = theme.text(TextToken::Primary);
            visual.cursor = Cursor::Text;
            visual.border_color = if self.hovered || self.focused {
                theme.brand(Shade::Base)
            } else {
                theme.border(BorderToken::Level2)
            };
            if self.focused {
                visual.focus_ring = Some(theme.brand(Shade::Focus));
                visual.focus_ring_width = 2.0;
            }
        }
        if let Some(width) = self.width {
            layout.width = Length::px(width);
        }
        Style { layout, visual }
    }

    fn apply_style(&self, cx: &mut Ctx<'_>) {
        let parts = self.style(cx);
        cx.set_layout(self.root, parts.layout);
        cx.set_visual(self.root, parts.visual);
    }

    fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        if disabled {
            self.hovered = false;
            self.focused = false;
        }
    }
}

impl Widget for TextFieldWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let font = font_spec(theme.font(FontToken::BodyMedium));
        let data = NodeData::TextInput {
            initial: Arc::from(""),
            placeholder: Arc::clone(&self.placeholder),
            font,
            multiline: false,
            secure: self.secure,
            passive: false,
            ime: true,
            placeholder_color: Some(theme.text(TextToken::Placeholder)),
            selection_color: Some(theme.color(ColorToken::Ramp(Ramp::Brand, 2))),
        };
        let root = cx.create(data);
        self.root = root;
        self.apply_style(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            UiEventKind::GotFocus => self.focused = true,
            UiEventKind::LostFocus => self.focused = false,
            _ => return EventFlow::Pass,
        }
        self.apply_style(cx);
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_style(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<TextFieldMsg>() else {
            return false;
        };
        match msg {
            TextFieldMsg::Value(value) => cx.set_value(self.root, value),
            TextFieldMsg::Secure(secure) => {
                if self.secure != *secure {
                    self.secure = *secure;
                    if let Some(mut data) = cx.node(self.root).map(|node| node.data().clone())
                        && let NodeData::TextInput { secure: slot, .. } = &mut data
                    {
                        *slot = *secure;
                        cx.set_data(self.root, data);
                    }
                }
            }
            TextFieldMsg::Width(width) => {
                self.width = Some(*width);
                self.apply_style(cx);
            }
            TextFieldMsg::Disabled(disabled) => {
                self.set_disabled(*disabled);
                self.apply_style(cx);
            }
        }
        true
    }
}
