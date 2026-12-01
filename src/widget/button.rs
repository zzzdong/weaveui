//! `button` 控件。
//!
//! 用户面是轻量值句柄；视觉状态机住在 `WidgetTree` 里的 `ButtonWidget`。

use super::ctx::{Ctx, StyleMsg, Widget};
use super::theme::{
    BgToken, BorderToken, ControlHeight, ControlTone, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length, NodeData,
    PointerButton, PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Color, Corners, Edges};
use std::any::Any;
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

/// 按钮值句柄：身份 + 根节点，不含视觉状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Button {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

/// 控制消息。
enum ButtonMsg {
    Label(Arc<str>),
    Variant(ButtonVariant),
    Disabled(bool),
    Active(bool),
    Tooltip(Option<Arc<str>>),
    Width(f64),
    Border(Edges),
    Icon(Icon),
}

/// 实例表里的按钮状态机。
pub(crate) struct ButtonWidget {
    root: Element,
    label: Element,
    icon: Option<Element>,
    text: Arc<str>,
    disabled: bool,
    hovered: bool,
    pressed: bool,
    active: bool,
    variant: ButtonVariant,
}

impl Button {
    /// 切到指定外观。
    pub fn set_variant(&self, cx: &mut Ctx<'_>, variant: ButtonVariant) {
        cx.tell(self.id, ButtonMsg::Variant(variant));
    }

    /// 切换按钮的激活态（用于工具栏开关）。
    pub fn set_active(&self, cx: &mut Ctx<'_>, active: bool) {
        cx.tell(self.id, ButtonMsg::Active(active));
    }

    /// 在父节点下建一个按钮。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>) -> Self {
        let handle = cx.mount_control(parent, ButtonWidget::new(text.into()));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 换文案。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.id, ButtonMsg::Label(text.into()));
    }

    /// 禁用（不参与命中、换成禁用色）。
    pub fn set_disabled(&self, cx: &mut Ctx<'_>, disabled: bool) {
        cx.tell(self.id, ButtonMsg::Disabled(disabled));
    }

    /// 设置悬浮提示。
    pub fn set_tooltip(&self, cx: &mut Ctx<'_>, tooltip: Option<Arc<str>>) {
        cx.tell(self.id, ButtonMsg::Tooltip(tooltip));
    }

    /// 设置按钮宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.tell(self.id, ButtonMsg::Width(width));
    }

    /// 设置边框。
    pub fn set_border(&self, cx: &mut Ctx<'_>, border: Edges) {
        cx.tell(self.id, ButtonMsg::Border(border));
    }

    /// 设置图标（适合图标按钮与带图标动作按钮）。
    pub fn set_icon(&self, cx: &mut Ctx<'_>, icon: Icon) {
        cx.tell(self.id, ButtonMsg::Icon(icon));
    }
}

impl ButtonWidget {
    fn new(text: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            icon: None,
            text,
            disabled: false,
            hovered: false,
            pressed: false,
            active: false,
            variant: ButtonVariant::Base,
        }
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
                    layout.border = Edges::all(1.0);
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

    fn apply_style(&self, cx: &mut Ctx<'_>) {
        let parts = Self::style(cx, self.variant, self.disabled, self.hovered, self.pressed, self.active);
        cx.set_layout(self.root, parts.layout);
        cx.set_visual(self.root, parts.visual);
    }

    fn set_icon(&mut self, cx: &mut Ctx<'_>, icon: Icon) {
        let data = NodeData::Icon { icon, size: 16.0 };
        if let Some(node) = self.icon {
            cx.set_data(node, data);
            return;
        }
        let node = cx.create_child(self.root, data);
        let mut visual = VisualStyle::default();
        visual.inherit_color = true;
        visual.pointer_events = PointerEvents::None;
        cx.set_layout(node, LayoutStyle::default());
        cx.set_visual(node, visual);
        self.icon = Some(node);
    }

    fn set_disabled(&mut self, disabled: bool) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        if disabled {
            self.hovered = false;
            self.pressed = false;
        }
    }
}

impl Widget for ButtonWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let parts = Self::style(cx, self.variant, self.disabled, self.hovered, self.pressed, self.active);
        cx.set_layout(root, parts.layout);
        cx.set_visual(root, parts.visual);

        let font = font_spec(cx.theme().font(FontToken::BodyMedium));
        let mut label_visual = VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font,
            },
        );
        cx.set_layout(label, LayoutStyle::default());
        cx.set_visual(label, label_visual);

        self.root = root;
        self.label = label;
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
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
        // 视觉态不阻止宿主继续观察同一事件；Handled 只表示「到此为止」。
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
        let Some(msg) = msg.downcast_ref::<ButtonMsg>() else {
            return false;
        };
        match msg {
            ButtonMsg::Label(text) => {
                self.text = Arc::clone(text);
                cx.set_text(self.label, Arc::clone(text));
            }
            ButtonMsg::Variant(variant) => {
                self.variant = *variant;
                self.apply_style(cx);
            }
            ButtonMsg::Disabled(disabled) => {
                self.set_disabled(*disabled);
                self.apply_style(cx);
            }
            ButtonMsg::Active(active) => {
                if self.active != *active {
                    self.active = *active;
                    self.apply_style(cx);
                }
            }
            ButtonMsg::Tooltip(tooltip) => cx.set_tooltip(self.root, tooltip.clone()),
            ButtonMsg::Width(width) => cx.edit_layout(self.root, |layout| {
                layout.width = Length::px(*width);
            }),
            ButtonMsg::Border(border) => cx.edit_layout(self.root, |layout| {
                layout.border = *border;
            }),
            ButtonMsg::Icon(icon) => self.set_icon(cx, *icon),
        }
        true
    }
}
