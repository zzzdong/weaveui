//! `text_field` 控件。
//!
//! 编辑真值（文本 / 光标 / 选区）在 DOM 原语状态里；句柄 setter 直接写节点，
//! 实例只保留 hover / focus 两个瞬时态。禁用态以 `PointerEvents::None` 为准。

use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{Cursor, Element, EventFlow, Length, NodeData, PointerEvents, UiEvent, UiEventKind};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ColorToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Ramp, Shade, SizeToken,
    TextToken,
};

/// 单行输入框值句柄。
#[derive(Debug, Clone, Copy)]
pub struct TextField {
    /// 根节点（就是 `TextInput` 本身）。
    pub root: Element,
}

pub(crate) struct TextFieldWidget {
    root: Element,
    placeholder: Arc<str>,
    hovered: bool,
    focused: bool,
}

impl TextField {
    /// 在父节点下建一个单行输入框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, placeholder: &str) -> Self {
        let handle = cx.mount_control(parent, TextFieldWidget::new(Arc::from(placeholder)));
        Self { root: handle.root }
    }

    /// 由根节点重建只读句柄（组合控件读回用）。
    pub(crate) fn from_root(root: Element) -> Self {
        Self { root }
    }

    /// 当前文本（原语状态是唯一真源）。
    #[must_use]
    pub fn value(&self, cx: &Ctx<'_>) -> String {
        cx.value(self.root).unwrap_or_default()
    }

    /// 程序化写文本。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: &str) {
        cx.set_value(self.root, value);
    }

    /// 切换密码模式：绘制期用圆点掩码，编辑真值仍是原文。
    pub fn set_secure(&self, cx: &mut Ctx<'_>, secure: bool) {
        let Some(mut data) = cx.node(self.root).map(|node| node.data().clone()) else {
            return;
        };
        if let NodeData::TextInput { secure: slot, .. } = &mut data {
            *slot = secure;
            cx.set_data(self.root, data);
        }
    }

    /// 改宽度：只动宽度字段，宿主的其它样式不受影响。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.root, |layout| layout.width = Length::px(width));
    }

    /// 禁用 / 启用：禁用即不可命中，实例从 `PointerEvents` 读回该状态。
    pub fn set_disabled(&self, cx: &mut Ctx<'_>, disabled: bool) {
        TextFieldWidget::apply(cx, self.root, false, false, disabled);
    }
}

impl TextFieldWidget {
    fn new(placeholder: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            placeholder,
            hovered: false,
            focused: false,
        }
    }

    /// 禁用态住在 DOM：不可命中即禁用。
    fn is_disabled(cx: &Ctx<'_>, root: Element) -> bool {
        cx.node(root)
            .is_some_and(|node| node.visual().pointer_events == PointerEvents::None)
    }

    /// 只改本控件托管的字段（不含宽度），宿主写入的宽度不会被擦掉。
    fn apply(cx: &mut Ctx<'_>, root: Element, hovered: bool, focused: bool, disabled: bool) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let height = theme.px(SizeToken::Comp(ControlHeight::M));
        let radius = theme.radius(RadiusToken::Default);
        let (background, color, cursor, border, ring) = if disabled {
            (
                theme.bg(BgToken::ComponentDisabled),
                theme.text(TextToken::Disabled),
                Cursor::NotAllowed,
                theme.border(BorderToken::Level2),
                None,
            )
        } else {
            let border = if hovered || focused {
                theme.brand(Shade::Base)
            } else {
                theme.border(BorderToken::Level2)
            };
            let ring = focused.then(|| theme.brand(Shade::Focus));
            (
                theme.bg(BgToken::SpecialComponent),
                theme.text(TextToken::Primary),
                Cursor::Text,
                border,
                ring,
            )
        };
        cx.edit_layout(root, |layout| {
            layout.height = Length::px(height);
            layout.padding = Edges::new(0.0, padding, 0.0, padding);
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(root, |visual| {
            visual.corner_radius = Corners::all(radius);
            visual.background = background;
            visual.color = color;
            visual.cursor = cursor;
            visual.border_color = border;
            visual.pointer_events = if disabled {
                PointerEvents::None
            } else {
                PointerEvents::Auto
            };
            visual.focus_ring = ring;
            visual.focus_ring_width = if ring.is_some() { 2.0 } else { 0.0 };
        });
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
            secure: false,
            passive: false,
            ime: true,
            placeholder_color: Some(theme.text(TextToken::Placeholder)),
            selection_color: Some(theme.color(ColorToken::Ramp(Ramp::Brand, 2))),
        };
        let root = cx.create(data);
        self.root = root;
        Self::apply(cx, root, false, false, false);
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
        let disabled = Self::is_disabled(cx, self.root);
        Self::apply(cx, self.root, self.hovered, self.focused, disabled);
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let disabled = Self::is_disabled(cx, self.root);
        Self::apply(cx, self.root, self.hovered, self.focused, disabled);
    }
}
