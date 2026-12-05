//! `button` 控件。
//!
//! 用户面是轻量句柄：直接写节点；实例只负责收事件与重算主题样式。
//! 句柄与实例共享一份 `ButtonState`（单线程 `Rc<Cell<_>>`），这样 setter 改完配置后
//! 能立刻按最新状态重绘，实例处理 hover 时读到的也是同一份值。

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length, NodeData,
    PointerButton, PointerEvents, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ControlHeight, ControlTone, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
};
use std::cell::Cell;
use std::rc::Rc;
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

/// 控件状态：配置（variant / disabled / active）与瞬时交互态（hover / pressed）。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ButtonState {
    pub(crate) variant: ButtonVariant,
    pub(crate) disabled: bool,
    pub(crate) active: bool,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
}

/// 按钮句柄：持有要写的节点与共享状态，不含视觉样式。
#[derive(Debug, Clone)]
pub struct Button {
    /// 根节点。
    pub root: Element,
    label: Element,
    state: Rc<Cell<ButtonState>>,
    icon: Rc<Cell<Option<Element>>>,
}

super::util::impl_widget_handle!(Button);

/// 实例表里的按钮：收事件、按主题重算样式。
pub(crate) struct ButtonWidget {
    root: Element,
    state: Rc<Cell<ButtonState>>,
    /// 上一帧的交互态——用来判断 transition 是否该开。
    /// 只在 hover ↔ normal 切换期间开 0.2s 过渡；pressed 必须即时。
    prev: ButtonState,
}

impl Button {
    /// 在父节点下建一个按钮。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>) -> Self {
        let state = Rc::new(Cell::new(ButtonState::default()));
        let handle = cx.mount_control(parent, ButtonWidget::new(Rc::clone(&state)));
        let root = handle.root;
        // 内部零件从根节点子序列取（与 `Card` 同法）。
        let label = cx
            .node(root)
            .expect("按钮根节点存在")
            .child_nodes()
            .first()
            .copied()
            .expect("按钮文本节点存在");
        cx.set_text(label, text);
        Self {
            root,
            label,
            state,
            icon: Rc::new(Cell::new(None)),
        }
    }

    /// 换文案：直接写文本节点。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }

    /// 切到指定外观。
    pub fn set_variant(&self, cx: &mut Ctx<'_>, variant: ButtonVariant) {
        let mut state = self.state.get();
        if state.variant == variant {
            return;
        }
        state.variant = variant;
        self.state.set(state);
        ButtonWidget::render_static(cx, self.root, state);
    }

    /// 切换按钮的激活态（用于工具栏开关）。
    pub fn set_active(&self, cx: &mut Ctx<'_>, active: bool) {
        let mut state = self.state.get();
        if state.active == active {
            return;
        }
        state.active = active;
        self.state.set(state);
        ButtonWidget::render_static(cx, self.root, state);
    }

    /// 禁用（不可命中、换成禁用色）。
    pub fn set_disabled(&self, cx: &mut Ctx<'_>, disabled: bool) {
        let mut state = self.state.get();
        if state.disabled == disabled {
            return;
        }
        state.disabled = disabled;
        if disabled {
            state.hovered = false;
            state.pressed = false;
        }
        self.state.set(state);
        ButtonWidget::render_static(cx, self.root, state);
    }

    /// 设置悬浮提示。
    pub fn set_tooltip(&self, cx: &mut Ctx<'_>, tooltip: Option<Arc<str>>) {
        cx.set_tooltip(self.root, tooltip);
    }

    /// 设置按钮宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.root, |layout| layout.width = Length::px(width));
    }

    /// 设置边框。
    pub fn set_border(&self, cx: &mut Ctx<'_>, border: Edges) {
        cx.edit_layout(self.root, |layout| layout.border = border);
    }

    /// 设置图标（适合图标按钮与带图标动作按钮）。
    pub fn set_icon(&self, cx: &mut Ctx<'_>, icon: Icon) {
        let data = NodeData::Icon { icon, size: 16.0 };
        if let Some(node) = self.icon.get() {
            cx.set_data(node, data);
            return;
        }
        let node = cx.create_child(self.root, data);
        let mut visual = VisualStyle::default();
        visual.inherit_color = true;
        visual.pointer_events = PointerEvents::None;
        cx.set_layout(node, LayoutStyle::default());
        cx.set_visual(node, visual);
        self.icon.set(Some(node));
    }
}

impl ButtonWidget {
    fn new(state: Rc<Cell<ButtonState>>) -> Self {
        Self {
            root: Element::default(),
            state,
            prev: ButtonState::default(),
        }
    }

    /// 根据 prev→cur 状态变化判断本帧该不该开过渡。
    ///
    /// 不对称规则：hover enter 淡入 0.2s，hover leave 瞬时恢复。
    /// pressed / disabled / active 全程关过渡（必须即时反馈）。
    fn transition_duration(&self, cur: ButtonState) -> f64 {
        if cur.disabled || cur.active {
            return 0.0;
        }
        let prev = self.prev;
        if prev.pressed || cur.pressed {
            return 0.0;
        }
        match (prev.hovered, cur.hovered) {
            (false, true) => 0.2, // enter 淡入
            _ => 0.0,             // leave / 不变 / 首次 mount
        }
    }

    /// 用当前主题与视觉状态生成完整样式。
    fn style(cx: &Ctx<'_>, state: ButtonState) -> Style {
        let theme = cx.theme();
        let palette = theme.tone(ControlTone::Primary);
        let ButtonState {
            variant,
            disabled,
            active,
            hovered,
            pressed,
        } = state;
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

    /// 只改本控件托管的字段，宿主写入的宽度 / 文案 / tooltip 不会被擦掉。
    ///
    /// 实例方法：有 prev 状态追踪，自动判断 transition 开不开。
    /// 每帧调用：prev 状态用于决定 transition 开不开，之后推进 prev。
    fn render(&mut self, cx: &mut Ctx<'_>, state: ButtonState) {
        let duration = self.transition_duration(state);
        let parts = Self::style(cx, state);
        Self::apply_style(cx, self.root, &parts, Some(duration));
        self.prev = state;
    }

    /// 外部强制切换（set_disabled / set_active / set_variant）用的静态版本：
    /// 不走 transition 计算（外部强制同步本来就不该产生过渡）。
    fn render_static(cx: &mut Ctx<'_>, root: Element, state: ButtonState) {
        let parts = Self::style(cx, state);
        Self::apply_style(cx, root, &parts, Some(0.0));
    }

    fn apply_style(cx: &mut Ctx<'_>, root: Element, parts: &Style, transition: Option<f64>) {
        cx.edit_layout(root, |layout| {
            layout.direction = parts.layout.direction;
            layout.height = parts.layout.height;
            layout.padding = parts.layout.padding;
            layout.justify_content = parts.layout.justify_content;
            layout.align_items = parts.layout.align_items;
            layout.border = parts.layout.border;
        });
        cx.edit_visual(root, |visual| {
            visual.background = parts.visual.background;
            visual.border_color = parts.visual.border_color;
            visual.border_dash = parts.visual.border_dash;
            visual.color = parts.visual.color;
            visual.corner_radius = parts.visual.corner_radius;
            visual.cursor = parts.visual.cursor;
            visual.pointer_events = parts.visual.pointer_events;
            if let Some(d) = transition {
                visual.transition_duration = d;
            }
        });
    }
}

impl Widget for ButtonWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let font = font_spec(cx.theme().font(FontToken::BodyMedium));
        let mut label_visual = VisualStyle::default();
        label_visual.inherit_color = true;
        label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font,
            },
        );
        cx.set_layout(label, LayoutStyle::default());
        cx.set_visual(label, label_visual);
        self.root = root;
        self.render(cx, self.state.get());
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        let mut state = self.state.get();
        match &event.kind {
            UiEventKind::PointerEnter { .. } => state.hovered = true,
            UiEventKind::PointerLeave { .. } => {
                state.hovered = false;
                state.pressed = false;
            }
            UiEventKind::PointerDown {
                button: PointerButton::Primary,
                ..
            } if !state.disabled => state.pressed = true,
            // 只认领自己按下周期的抬起；无关的 Up 放行给后面的控件 / 父级。
            UiEventKind::PointerUp {
                button: PointerButton::Primary,
                ..
            } if state.pressed => state.pressed = false,
            _ => return EventFlow::Pass,
        }
        self.state.set(state);
        self.render(cx, state);
        // 视觉态不阻止宿主继续观察同一事件；Handled 只表示「到此为止」。
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render(cx, self.state.get());
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Button {
    fn kind(&self) -> &'static str {
        "<Button>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        self.set_label(cx, value);
    }
    fn set_enabled(&mut self, cx: &mut Ctx<'_>, enabled: bool) {
        self.set_disabled(cx, !enabled);
    }
    fn set_active(&mut self, cx: &mut Ctx<'_>, active: bool) {
        Button::set_active(self, cx, active);
    }
}
