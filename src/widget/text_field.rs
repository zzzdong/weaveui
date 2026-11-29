//! `text_field` 控件。

use super::ctx::Ctx;
use super::theme::{
    BgToken, BorderToken, ColorToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Ramp, Shade, SizeToken,
    TextToken,
};
use super::util::font_spec;
use crate::dom::{
    Cursor, Element, EventFlow, LayoutStyle, Length, NodeData, PointerEvents, Style, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges};
use std::sync::Arc;

/// 单行输入框句柄。
#[derive(Debug, Clone, Copy)]
pub struct TextField {
    /// 根节点（就是 `TextInput` 本身）。
    pub root: Element,
    disabled: bool,
    hovered: bool,
    focused: bool,
    width: Option<f64>,
    secure: bool,
}

impl TextField {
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
        {
            let parts = self.style(cx);
            cx.set_layout(self.root, parts.layout);
            cx.set_visual(self.root, parts.visual);
        }
    }

    /// 在父节点下建一个单行输入框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, placeholder: &str) -> Self {
        let font = font_spec(cx.theme().font(FontToken::BodyMedium));
        let data = NodeData::TextInput {
            initial: Arc::from(""),
            placeholder: Arc::from(placeholder),
            font,
            multiline: false,
            secure: false,
            passive: false,
            ime: true,
            placeholder_color: Some(cx.theme().text(TextToken::Placeholder)),
            selection_color: Some(cx.theme().color(ColorToken::Ramp(Ramp::Brand, 2))),
        };
        let root = cx.create_child(parent, data);
        let field = Self {
            root,
            disabled: false,
            hovered: false,
            focused: false,
            width: None,
            secure: false,
        };
        field.apply_style(cx);
        field
    }

    /// 处理节点级指针与焦点事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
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
        EventFlow::Handled
    }

    /// 当前文本。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> String {
        cx.value(self.root).unwrap_or_default()
    }

    /// 程序化写文本。
    pub fn set_value(&mut self, cx: &mut Ctx<'_>, value: &str) {
        cx.set_value(self.root, value);
    }

    /// 切换密码模式：绘制期用圆点掩码，编辑真值仍是原文。
    pub fn set_secure(&mut self, cx: &mut Ctx<'_>, secure: bool) {
        if self.secure == secure {
            return;
        }
        self.secure = secure;
        let Some(mut data) = cx.node(self.root).map(|node| node.data().clone()) else {
            return;
        };
        if let NodeData::TextInput { secure: slot, .. } = &mut data {
            *slot = secure;
        }
        cx.set_data(self.root, data);
    }

    /// 改宽度（保留其余样式）。
    pub fn set_width(&mut self, cx: &mut Ctx<'_>, width: f64) {
        self.width = Some(width);
        self.apply_style(cx);
    }

    /// 禁用。
    pub fn set_disabled(&mut self, cx: &mut Ctx<'_>, disabled: bool) {
        self.disabled = disabled;
        if disabled {
            self.hovered = false;
            self.focused = false;
        }
        self.apply_style(cx);
    }

    /// 从当前主题重建样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_style(cx);
    }
}
