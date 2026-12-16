//! Drawer — 侧边浮层面板。
//!
//! 不是 Dialog 居中模态，而是贴窗口某一侧的面板。面板 chrome（shadow / corner_radius）
//! 由控件自建，内容槽（panel）由宿主往里填子树。开合是面板在
//! 「隐藏持有根 ↔ 浮层根」之间搬迁，内容与控件实例全程保活。

use std::cell::Cell;
use std::rc::Rc;

use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, FlexDirection, JustifyContent, Length, NodeData, OverlaySide,
    OverlaySpec, PointerEvents, RawCommand,
};
use crate::geom::Corners;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, attr as util_attr};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget};
use crate::widget::theme::{BgToken, RadiusToken, ShadowToken};

/// Drawer 句柄——宿主持有，往里塞子节点或开/关面板。
///
/// 用法：
/// ```ignore
/// let drawer = Drawer::build(cx, parent, DrawerSide::Right);
/// let content = cx.create_child(drawer.panel, NodeData::Div);
/// drawer.open(cx);
/// drawer.close(cx);
/// ```
#[derive(Debug, Clone)]
pub struct Drawer {
    pub root: Element,
    pub panel: Element,
    state: Rc<Cell<DrawerState>>,
}

/// 贴窗口哪一侧。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerSide {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

impl From<DrawerSide> for OverlaySide {
    fn from(s: DrawerSide) -> Self {
        match s {
            DrawerSide::Left => OverlaySide::Left,
            DrawerSide::Right => OverlaySide::Right,
            DrawerSide::Top => OverlaySide::Top,
            DrawerSide::Bottom => OverlaySide::Bottom,
        }
    }
}

impl DrawerSide {
    /// 从 XML attr `"left" | "right" | "top" | "bottom"` 解析，非法/缺失默认 Right。
    #[cfg(feature = "markup")]
    pub fn from_xml_attr(value: Option<&str>) -> Self {
        match value {
            Some("left") => DrawerSide::Left,
            Some("top") => DrawerSide::Top,
            Some("bottom") => DrawerSide::Bottom,
            _ => DrawerSide::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct DrawerState {
    open: Option<OverlayHandle>,
    side: DrawerSide,
}

pub(crate) struct DrawerWidget {
    root: Element,
    panel: Element,
    state: Rc<Cell<DrawerState>>,
}

impl DrawerWidget {
    fn new(state: Rc<Cell<DrawerState>>) -> Self {
        Self {
            root: Element::default(),
            panel: Element::default(),
            state,
        }
    }

    fn close(&mut self, cx: &mut Ctx<'_>) -> bool {
        let handle = self.state.get().open;
        let Some(handle) = handle else {
            return false;
        };
        cx.append(self.root, self.panel);
        cx.close_overlay(handle);
        let state = self.state.get();
        self.state.set(DrawerState {
            open: None,
            side: state.side,
        });
        true
    }
}

impl Drawer {
    /// 在父节点下 mount Drawer，返回句柄。面板初始隐藏。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, side: DrawerSide) -> Self {
        let state = Rc::new(Cell::new(DrawerState { open: None, side }));
        let _handle = cx.mount_control(parent, DrawerWidget::new(Rc::clone(&state)));
        let root = _handle.root;
        let children = cx.node(root).expect("Drawer 根节点存在").child_nodes();
        let panel = children[0];
        Self { root, panel, state }
    }

    /// markup 构建入口：从 attrs 取 `side`。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let side = DrawerSide::from_xml_attr(util_attr(attrs, "side"));
        Self::build(cx, parent, side)
    }

    /// 当前是否展开。
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.state.get().open.is_some()
    }

    /// 面板节点——宿主往里塞子节点（Header / Body / Footer 都行）。
    #[must_use]
    pub fn panel(&self) -> Element {
        self.panel
    }

    /// 打开 Drawer 浮层。
    pub fn open(&self, cx: &mut Ctx<'_>) {
        if self.is_open() {
            return;
        }
        let state = self.state.get();
        let spec = OverlaySpec::window_side(state.side.into())
            .fit_content()
            .dismiss(DismissPolicy::All);
        let owner = cx.handle_of(self.root).id;
        let handle = cx.open_overlay_for(owner, spec);
        cx.append(handle.root, self.panel);
        self.state.set(DrawerState {
            open: Some(handle),
            side: state.side,
        });
    }

    /// 关闭 Drawer。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        let handle = self.state.get().open;
        let Some(handle) = handle else {
            return;
        };
        cx.append(self.root, self.panel);
        cx.close_overlay(handle);
        let state = self.state.get();
        self.state.set(DrawerState {
            open: None,
            side: state.side,
        });
    }
}

impl Widget for DrawerWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| layout.display = Display::None);

        let panel = cx.create_child(root, NodeData::Div);
        let state = self.state.get();
        cx.edit_layout(panel, |layout| {
            layout.direction = FlexDirection::Column;
            match state.side {
                DrawerSide::Left | DrawerSide::Right => layout.width = Length::px(400.0),
                DrawerSide::Top | DrawerSide::Bottom => layout.height = Length::px(500.0),
            }
            layout.align_items = AlignItems::Stretch;
            layout.justify_content = JustifyContent::Start;
        });
        cx.edit_visual(panel, |visual| {
            visual.background = theme.bg(BgToken::Container);
            visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
            visual.shadow = Some(theme.shadow(ShadowToken::Three));
            visual.cursor = Cursor::Default;
            visual.pointer_events = PointerEvents::Auto;
        });

        self.root = root;
        self.panel = panel;
        root
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let open = self.state.get().open;
        match command {
            RawCommand::OverlayDismiss { key, .. } if open.is_some_and(|h| h.key == *key) => {
                // Drawer 关闭动作——和 Dialog 不同，Drawer 不需要 notify_parent（内容由宿主自行恢复）。
                self.close(cx);
                false
            }
            _ => false,
        }
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Drawer {
    fn kind(&self) -> &'static str {
        "<Drawer>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn content_parent(&self) -> Element {
        self.panel
    }
    fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        if value {
            self.open(cx);
        } else {
            self.close(cx);
        }
    }
}
