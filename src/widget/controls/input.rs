//! `input` 控件。
//!
//! 编辑真值（文本 / 光标 / 选区）在 DOM 原语状态里；句柄 setter 直接写节点，
//! 实例只保留 hover / focus / 右键菜单三个瞬时态。禁用态与右键菜单开关以节点现状为准。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, EditAction, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle,
    Length, NodeData, OverlaySpec, PointerEvents, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind,
};
use crate::geom::{Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, bool_attr};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ColorToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Ramp, Shade, SizeToken,
    TextToken,
};

/// 未显式指定宽度时输入框的最小宽度。
///
/// TDesign 的 `.t-input` 是 `width: 100%`，宽度来自外层容器；本布局没有百分比长度，
/// 用一个最小宽度避免输入框塌成 placeholder 的内容宽，外层给多少仍可继续撑开。
const DEFAULT_MIN_WIDTH: f64 = 180.0;

/// 单行输入框值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Input {
    /// 根节点（就是 `TextInput` 本身）。
    pub root: Element,
}

super::util::impl_widget_handle!(Input);

pub(crate) struct InputWidget {
    root: Element,
    placeholder: Arc<str>,
    hovered: bool,
    focused: bool,
    menu: Option<ContextMenu>,
    /// 菜单行悬停项。
    menu_hover: Option<Element>,
}

/// 打开中的右键菜单：浮层句柄 + 面板 + 「行 → 编辑动作」。
struct ContextMenu {
    handle: OverlayHandle,
    panel: Element,
    rows: Vec<(Element, EditAction)>,
}

/// 菜单项（顺序即显示顺序）。
const MENU_ITEMS: [(&str, EditAction); 4] = [
    ("剪切", EditAction::Cut),
    ("复制", EditAction::Copy),
    ("粘贴", EditAction::Paste),
    ("全选", EditAction::SelectAll),
];

impl Input {
    /// 从 XML 属性创建输入框。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let placeholder = util_attr(attrs, "placeholder").unwrap_or("");
        let field = Input::build(cx, parent, placeholder);
        if let Some(v) = util_attr(attrs, "value") {
            field.set_value(cx, v);
        }
        if bool_attr(attrs, "secure", false) {
            field.set_secure(cx, true);
        }
        field
    }

    /// 在父节点下建一个单行输入框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, placeholder: &str) -> Self {
        let handle = cx.mount_control(parent, InputWidget::new(Arc::from(placeholder)));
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

    /// 改宽度：固定宽度会覆盖默认最小宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.root, |layout| {
            layout.width = Length::px(width);
            layout.min_width = Length::Auto;
        });
    }

    /// 禁用 / 启用：禁用即不可命中，实例从 `PointerEvents` 读回该状态。
    pub fn set_disabled(&self, cx: &mut Ctx<'_>, disabled: bool) {
        InputWidget::apply(cx, self.root, false, false, disabled);
    }

    /// 右键菜单开关（默认开）。开关住 DOM，句柄保持 `Copy`。
    pub fn set_context_menu(&self, cx: &mut Ctx<'_>, enabled: bool) {
        let Some(mut data) = cx.node(self.root).map(|node| node.data().clone()) else {
            return;
        };
        if let NodeData::TextInput { context_menu: slot, .. } = &mut data {
            *slot = enabled;
            cx.set_data(self.root, data);
        }
    }
}

impl InputWidget {
    fn new(placeholder: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            placeholder,
            hovered: false,
            focused: false,
            menu: None,
            menu_hover: None,
        }
    }

    /// 禁用态住在 DOM：不可命中即禁用。
    fn is_disabled(cx: &Ctx<'_>, root: Element) -> bool {
        cx.node(root)
            .is_some_and(|node| node.visual().pointer_events == PointerEvents::None)
    }

    /// 右键菜单开关也住在 DOM。
    fn menu_enabled(cx: &Ctx<'_>, root: Element) -> bool {
        cx.node(root)
            .is_some_and(|node| matches!(node.data(), NodeData::TextInput { context_menu: true, .. }))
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

    /// 打开右键菜单：每次现建（4 行，关闭时随浮层一起删）。
    fn open_menu(&mut self, cx: &mut Ctx<'_>, x: f64, y: f64) {
        if self.menu.is_some() {
            return;
        }
        let theme = cx.theme_shared();
        let spec = OverlaySpec::at(x, y).fit_content().dismiss(DismissPolicy::All);
        let handle = cx.open_overlay(spec);
        let panel = cx.create_child(handle.root, NodeData::Div);
        cx.edit_layout(panel, |layout| {
            layout.direction = FlexDirection::Column;
            layout.width = Length::px(132.0);
            layout.padding = Edges::all(4.0);
            layout.border = Edges::all(1.0);
        });
        let radius = theme.radius(RadiusToken::Default);
        cx.edit_visual(panel, |visual| {
            visual.background = theme.bg(BgToken::Container);
            visual.border_color = theme.border(BorderToken::Level1);
            visual.corner_radius = Corners::all(radius);
        });

        let mut rows = Vec::with_capacity(MENU_ITEMS.len());
        for (label, action) in MENU_ITEMS {
            let row = cx.create_child(panel, NodeData::Div);
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: label.into(),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let mut text_visual = crate::dom::VisualStyle::default();
            text_visual.inherit_color = true;
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(text, LayoutStyle::default());
            cx.set_visual(text, text_visual);
            rows.push((row, action));
        }
        self.menu = Some(ContextMenu { handle, panel, rows });
        self.menu_hover = None;
        self.render_menu(cx);
    }

    fn close_menu(&mut self, cx: &mut Ctx<'_>) {
        self.menu_hover = None;
        if let Some(menu) = self.menu.take() {
            cx.close_overlay(menu.handle);
        }
    }

    /// 菜单行的样式（悬停高亮），主题切换时也会走到。
    fn render_menu(&self, cx: &mut Ctx<'_>) {
        let Some(menu) = &self.menu else {
            return;
        };
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let hover = theme.bg(BgToken::ContainerHover);
        let primary = theme.text(TextToken::Primary);
        cx.edit_visual(menu.panel, |visual| {
            visual.background = theme.bg(BgToken::Container);
            visual.border_color = theme.border(BorderToken::Level1);
        });
        for (row, _) in &menu.rows {
            let hovered = self.menu_hover == Some(*row);
            cx.edit_layout(*row, |layout| {
                layout.direction = FlexDirection::Row;
                layout.align_items = AlignItems::Center;
                layout.justify_content = JustifyContent::Start;
                layout.height = Length::px(28.0);
                layout.padding = Edges::new(0.0, padding, 0.0, padding);
            });
            cx.edit_visual(*row, |visual| {
                visual.cursor = Cursor::Pointer;
                visual.background = if hovered {
                    hover
                } else {
                    crate::geom::Color::TRANSPARENT
                };
                visual.color = primary;
            });
        }
    }
}

impl Widget for InputWidget {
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
            context_menu: true,
            placeholder_color: Some(theme.text(TextToken::Placeholder)),
            selection_color: Some(theme.color(ColorToken::Ramp(Ramp::Brand, 2))),
        };
        let root = cx.create(data);
        self.root = root;
        Self::apply(cx, root, false, false, false);
        cx.edit_layout(root, |layout| layout.min_width = Length::px(DEFAULT_MIN_WIDTH));
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        // 菜单行：悬停高亮。
        if let Some(menu) = &self.menu
            && menu.rows.iter().any(|(row, _)| *row == event.target)
        {
            let next = match &event.kind {
                UiEventKind::PointerEnter { .. } => Some(event.target),
                UiEventKind::PointerLeave { .. } => None,
                _ => return EventFlow::Pass,
            };
            if next != self.menu_hover {
                self.menu_hover = next;
                self.render_menu(cx);
            }
            return EventFlow::Pass;
        }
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

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::ContextClick { key, x, y, .. } if *key == self.root => {
                if Self::menu_enabled(cx, self.root) && !Self::is_disabled(cx, self.root) {
                    self.open_menu(cx, *x, *y);
                    return true;
                }
                false
            }
            RawCommand::Click { key: Some(key), .. } => {
                let Some(menu) = &self.menu else {
                    return false;
                };
                let Some((_, action)) = menu.rows.iter().find(|(row, _)| row == key).cloned() else {
                    return false;
                };
                cx.request_text_edit(self.root, action);
                self.close_menu(cx);
                true
            }
            RawCommand::OverlayDismiss { key, .. }
                if self.menu.as_ref().is_some_and(|menu| menu.handle.key == *key) =>
            {
                self.close_menu(cx);
                true
            }
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let disabled = Self::is_disabled(cx, self.root);
        Self::apply(cx, self.root, self.hovered, self.focused, disabled);
        self.render_menu(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Input {
    fn kind(&self) -> &'static str {
        "<Input>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_str(&mut self, cx: &mut Ctx<'_>, value: &str) {
        self.set_value(cx, value);
    }
    fn set_enabled(&mut self, cx: &mut Ctx<'_>, enabled: bool) {
        self.set_disabled(cx, !enabled);
    }
    fn is_text_input(&self, key: Element) -> bool {
        self.root == key
    }
}
