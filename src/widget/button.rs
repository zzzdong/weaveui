//! `button` 控件。

use super::ctx::Ctx;
use super::theme::{
    BgToken, BorderToken, ControlHeight, ControlTone, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    PointerButton, PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges};
use std::sync::Arc;

/// 按钮外观；与 TDesign `variant` 对齐（当前控件固定 primary 语义色档）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// 实底按钮（默认）。
    #[default]
    Base,
    /// 描边按钮：透明底 + 边框，hover 文字与边框变品牌色。
    Outline,
    /// 虚线描边按钮。
    Dashed,
    /// 文字按钮：无边框无底，hover 换容器底色。
    Text,
    /// 图标按钮：28×28 透明底、中性图标色，适合工具栏。
    Icon,
}

/// 按钮句柄：视觉状态由控件自己响应节点事件后写入 DOM。
#[derive(Debug, Clone)]
pub struct Button {
    /// 根节点。
    pub root: Element,
    /// 文本子节点。
    pub label: Element,
    disabled: bool,
    hovered: bool,
    pressed: bool,
    active: bool,
    variant: ButtonVariant,
}

impl Button {
    /// 切到指定外观（保持禁用 / 悬停状态）。
    pub fn set_variant(&mut self, cx: &mut Ctx<'_>, variant: ButtonVariant) {
        self.variant = variant;
        self.apply_style(cx);
    }

    /// 切换按钮的激活态（用于工具栏开关）。
    pub fn set_active(&mut self, cx: &mut Ctx<'_>, active: bool) {
        if self.active == active {
            return;
        }
        self.active = active;
        self.apply_style(cx);
    }

    /// 当前激活态。
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// 当前外观。
    #[must_use]
    pub const fn variant(&self) -> ButtonVariant {
        self.variant
    }

    /// 用当前主题与视觉状态生成完整样式。
    fn style(
        cx: &Ctx<'_>,
        variant: ButtonVariant,
        disabled: bool,
        hovered: bool,
        pressed: bool,
        active: bool,
    ) -> Style {
        let theme = cx.theme();
        let palette = theme.tone(ControlTone::Primary);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
        layout.padding = Edges::new(
            0.0,
            theme.px(SizeToken::PaddingLr(PaddingLr::L)),
            0.0,
            theme.px(SizeToken::PaddingLr(PaddingLr::L)),
        );
        if variant == ButtonVariant::Icon {
            let side = theme.px(SizeToken::Comp(ControlHeight::S));
            layout.width = Length::px(side);
            layout.height = Length::px(side);
            layout.padding = Edges::all(0.0);
        }
        layout.justify_content = JustifyContent::Center;
        layout.align_items = AlignItems::Center;
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        if disabled {
            visual.background = if variant == ButtonVariant::Base {
                palette.fill_disabled
            } else {
                Color::TRANSPARENT
            };
            visual.border_color = if matches!(variant, ButtonVariant::Outline | ButtonVariant::Dashed) {
                theme.border(BorderToken::Level2)
            } else {
                Color::TRANSPARENT
            };
            visual.color = theme.text(TextToken::Disabled);
            visual.cursor = Cursor::NotAllowed;
            visual.pointer_events = PointerEvents::None;
        } else {
            match variant {
                ButtonVariant::Base => {
                    visual.background = if pressed {
                        palette.fill_active
                    } else if hovered {
                        palette.fill_hover
                    } else {
                        palette.fill
                    };
                    visual.color = palette.on_fill;
                }
                ButtonVariant::Outline | ButtonVariant::Dashed => {
                    visual.background = if pressed {
                        theme.bg(BgToken::ContainerActive)
                    } else if hovered {
                        theme.bg(BgToken::ContainerHover)
                    } else {
                        Color::TRANSPARENT
                    };
                    let engaged = hovered || pressed;
                    visual.border_color = if engaged {
                        theme.brand(Shade::Hover)
                    } else {
                        palette.outline
                    };
                    visual.color = if engaged {
                        theme.brand(Shade::Hover)
                    } else {
                        palette.text
                    };
                    if variant == ButtonVariant::Dashed {
                        visual.border_dash = Some(4.0);
                    }
                }
                ButtonVariant::Text => {
                    visual.background = if pressed {
                        theme.bg(BgToken::ContainerActive)
                    } else if hovered {
                        theme.bg(BgToken::ContainerHover)
                    } else {
                        Color::TRANSPARENT
                    };
                    visual.color = if hovered || pressed {
                        theme.brand(Shade::Hover)
                    } else {
                        palette.text
                    };
                }
                ButtonVariant::Icon => {
                    visual.background = if active {
                        theme.bg(BgToken::ComponentActive)
                    } else if pressed {
                        theme.bg(BgToken::ContainerActive)
                    } else if hovered {
                        theme.bg(BgToken::ContainerHover)
                    } else {
                        Color::TRANSPARENT
                    };
                    visual.color = if active {
                        theme.brand(Shade::Base)
                    } else if hovered || pressed {
                        theme.brand(Shade::Hover)
                    } else {
                        theme.text(TextToken::Secondary)
                    };
                    visual.corner_radius = Corners::all(4.0);
                }
            }
            visual.cursor = Cursor::Pointer;
        }
        Style { layout, visual }
    }

    /// 在父节点下建一个按钮。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        {
            let parts = Self::style(cx, ButtonVariant::Base, false, false, false, false);
            cx.set_layout(root, parts.layout);
            cx.set_visual(root, parts.visual);
        }

        let font = font_spec(cx.theme().font(FontToken::BodyMedium));
        let label_layout = LayoutStyle::default();
        let mut label_visual = VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: text.into(),
                font,
            },
        );
        cx.set_layout(label, label_layout);
        cx.set_visual(label, label_visual.clone());
        Self {
            root,
            label,
            disabled: false,
            hovered: false,
            pressed: false,
            active: false,
            variant: ButtonVariant::Base,
        }
    }

    /// 处理节点级指针事件；只认领自己的根节点。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => {
                self.hovered = false;
                self.pressed = false;
            }
            UiEventKind::PointerDown {
                button: PointerButton::Primary,
                ..
            } if !self.disabled => self.pressed = true,
            // 只认领自己按下周期的抬起；无关的 Up 放行给后面的控件 / 父级。
            UiEventKind::PointerUp {
                button: PointerButton::Primary,
                ..
            } if self.pressed => self.pressed = false,
            _ => return EventFlow::Pass,
        }
        self.apply_style(cx);
        EventFlow::Handled
    }

    /// 把当前视觉状态重新写回 DOM。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_style(cx);
    }

    fn apply_style(&self, cx: &mut Ctx<'_>) {
        let parts = Self::style(cx, self.variant, self.disabled, self.hovered, self.pressed, self.active);
        cx.set_layout(self.root, parts.layout);
        cx.set_visual(self.root, parts.visual);
    }

    /// 换文案。
    pub fn set_label(&mut self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }

    /// 禁用（不参与命中、换成禁用色）。
    pub fn set_disabled(&mut self, cx: &mut Ctx<'_>, disabled: bool) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        if disabled {
            self.hovered = false;
            self.pressed = false;
        }
        self.apply_style(cx);
    }
}
