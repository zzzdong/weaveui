//! `dialog` 控件：模态浮层壳。
//!
//! 面板 chrome（边框 / 标题 / 关闭按钮）由控件自建并长期持有，`body` / `footer` 是宿主
//! 的内容槽。开合只是把面板在「隐藏持有根 ↔ 浮层根」之间搬迁，内容与控件实例全程保活。

use std::cell::Cell;
use std::rc::Rc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Display, Element, FlexDirection, Icon, JustifyContent, Length, NodeData,
    OverlaySpec, PointerEvents, RawCommand, TextVerticalAnchor,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, OverlayHandle, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, FontToken, MiscToken, RadiusToken, ShadowToken, SizeToken, TextToken,
};

/// Dialog 向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    /// 用户要求关闭（Esc / 点外部 / 关闭按钮）；浮层已收起，宿主可同步 `open` 状态。
    Dismissed,
}

/// 跨帧状态：浮层句柄、关闭策略，以及最近一次被 dismiss 的浮层身份。
#[derive(Debug, Clone, Copy)]
pub(crate) struct DialogState {
    open: Option<OverlayHandle>,
    /// 是否带遮罩（模态）。
    mask: bool,
    /// 关闭策略（Esc / 点外部）。
    dismiss: DismissPolicy,
    /// 让宿主（markup 的 `on-dismiss` 映射）事后还能认领这次关闭请求。
    last_dismissed: Option<Element>,
}

impl Default for DialogState {
    fn default() -> Self {
        Self {
            open: None,
            mask: true,
            dismiss: DismissPolicy::All,
            last_dismissed: None,
        }
    }
}

/// 模态对话框句柄；宿主往 `body` / `footer` 里建自己的子树。
#[derive(Debug, Clone)]
pub struct Dialog {
    /// 主树里的隐藏持有根（`display: none`）。
    pub root: Element,
    /// 内容槽。
    pub body: Element,
    /// 按钮槽（右对齐）。
    pub footer: Element,
    panel: Element,
    title: Element,
    state: Rc<Cell<DialogState>>,
}

super::util::impl_widget_handle!(Dialog);

pub(crate) struct DialogWidget {
    root: Element,
    panel: Element,
    title: Element,
    /// 关闭按钮可命中容器（包裹 Icon；Icon 叶子不命中）。
    close: Element,
    state: Rc<Cell<DialogState>>,
}

impl Dialog {
    /// 在父节点下建一个对话框（初始收起）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str) -> Self {
        let state = Rc::new(Cell::new(DialogState::default()));
        let handle = cx.mount_control(parent, DialogWidget::new(Rc::clone(&state)));
        let root = handle.root;
        let (panel, title_node, body, footer) = {
            let children = cx.node(root).expect("对话框根节点存在").child_nodes();
            let panel = children[0];
            let panel_children = cx.node(panel).expect("面板存在").child_nodes();
            let header = panel_children[0];
            let header_children = cx.node(header).expect("标题行存在").child_nodes();
            let _ = header_children[1];
            (panel, header_children[0], panel_children[1], panel_children[2])
        };
        cx.set_text(title_node, title);
        Self {
            root,
            body,
            footer,
            panel,
            title: title_node,
            state,
        }
    }

    /// 当前是否展开。
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.state.get().open.is_some()
    }

    /// 面板节点（用户声明的样式挂在它身上）。
    #[must_use]
    pub fn panel(&self) -> Element {
        self.panel
    }

    /// 这次关闭请求是不是本对话框发起的（markup 用它认领 `on-dismiss`）。
    #[must_use]
    pub fn was_dismissed(&self, key: Element) -> bool {
        self.state.get().last_dismissed == Some(key)
    }

    /// 展开：开一层模态浮层，并把面板搬进去。
    pub fn open(&self, cx: &mut Ctx<'_>) {
        if self.is_open() {
            return;
        }
        let state = self.state.get();
        let mut spec = OverlaySpec::centered().fit_content().dismiss(state.dismiss);
        if state.mask {
            spec = spec.mask(cx.theme().misc(MiscToken::MaskActive));
        }
        let owner = cx.handle_of(self.root).id;
        let handle = cx.open_overlay_for(owner, spec);
        cx.append(handle.root, self.panel);
        self.state.set(DialogState {
            open: Some(handle),
            ..state
        });
    }

    /// 收起：面板搬回隐藏持有根，再关浮层。
    pub fn close(&self, cx: &mut Ctx<'_>) {
        let handle = self.state.get().open;
        let Some(handle) = handle else {
            return;
        };
        cx.append(self.root, self.panel);
        cx.close_overlay(handle);
        let state = self.state.get();
        self.state.set(DialogState { open: None, ..state });
    }

    /// 换标题。
    pub fn set_title(&self, cx: &mut Ctx<'_>, title: &str) {
        cx.set_text(self.title, title);
    }

    /// 是否带遮罩（模态）。默认 `true`；`false` 时不拦截下层交互。
    pub fn set_mask(&self, mask: bool) {
        let mut state = self.state.get();
        state.mask = mask;
        self.state.set(state);
    }

    /// 关闭策略（Esc / 点外部）。默认两者都拦。
    pub fn set_dismiss(&self, dismiss: DismissPolicy) {
        let mut state = self.state.get();
        state.dismiss = dismiss;
        self.state.set(state);
    }

    /// 面板宽度（像素）。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.panel, |layout| layout.width = Length::px(width));
    }
}

impl DialogWidget {
    fn new(state: Rc<Cell<DialogState>>) -> Self {
        Self {
            root: Element::default(),
            panel: Element::default(),
            title: Element::default(),
            close: Element::default(),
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
        self.state.set(DialogState { open: None, ..state });
        true
    }

    /// 只重算 chrome 的颜色，不动宿主内容的字段。
    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let background = theme.bg(BgToken::Container);
        let border = theme.border(BorderToken::Level1);
        let radius = theme.radius(RadiusToken::Medium);
        let primary = theme.text(TextToken::Primary);
        let secondary = theme.text(TextToken::Secondary);
        let shadow = theme.shadow(ShadowToken::Three);
        cx.edit_visual(self.panel, |visual| {
            visual.background = background;
            visual.border_color = border;
            visual.corner_radius = Corners::all(radius);
            visual.shadow = Some(shadow);
        });
        cx.edit_visual(self.title, |visual| {
            visual.color = primary;
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        });
        // close 是可命中 Div（包裹 Icon），必须保证 pointer_events = Auto
        // 否则 Icon 父层整体不命中，Click 分支永不可达。
        cx.edit_visual(self.close, |visual| {
            visual.pointer_events = PointerEvents::Auto;
            visual.cursor = Cursor::Pointer;
        });
        // 内层 Icon 只负责视觉，不参与命中；颜色仍按主题设置。
        let close_children = cx.node(self.close).expect("close div存在").child_nodes();
        if let Some(icon) = close_children.first().copied() {
            cx.edit_visual(icon, |visual| visual.color = secondary);
        }
    }
}

impl Widget for DialogWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| layout.display = Display::None);

        let panel = cx.create_child(root, NodeData::Div);
        cx.edit_layout(panel, |layout| {
            layout.direction = FlexDirection::Column;
            layout.width = Length::px(360.0);
            layout.min_width = Length::px(240.0);
            layout.padding = Edges::new(20.0, 24.0, 20.0, 24.0);
            layout.gap = Size::new(0.0, 12.0);
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(panel, |visual| visual.cursor = Cursor::Default);

        let header = cx.create_child(panel, NodeData::Div);
        cx.edit_layout(header, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::SpaceBetween;
        });
        let title = cx.create_child(
            header,
            NodeData::Text {
                content: "".into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        // 关闭按钮外层 Div：可命中容器（Icon 叶子不参与命中，必须包一层）。
        let close = cx.create_child(header, NodeData::Div);
        cx.edit_layout(close, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Center;
            layout.padding = Edges::new(4.0, 4.0, 4.0, 4.0);
            layout.border = Edges::all(0.0);
        });
        cx.edit_visual(close, |visual| {
            visual.corner_radius = Corners::all(theme.radius(RadiusToken::Small));
        });
        let _icon = cx.create_child(
            close,
            NodeData::Icon {
                icon: Icon::Close,
                size: 16.0,
            },
        );

        let body = cx.create_child(panel, NodeData::Div);
        cx.edit_layout(body, |layout| {
            layout.direction = FlexDirection::Column;
            layout.gap = Size::new(0.0, theme.px(SizeToken::PaddingLr(crate::widget::theme::PaddingLr::S)));
        });

        let footer = cx.create_child(panel, NodeData::Div);
        cx.edit_layout(footer, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::End;
            layout.gap = Size::new(8.0, 0.0);
        });

        self.root = root;
        self.panel = panel;
        self.title = title;
        self.close = close;
        self.render(cx);
        root
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let open = self.state.get().open;
        match command {
            RawCommand::OverlayDismiss { key, .. } if open.is_some_and(|handle| handle.key == *key) => {
                // 自己收起，但**不消费**：宿主（markup 的 `on-dismiss`）还要把这次请求
                // 映射成业务动作，所以命令继续沿逻辑树冒泡。
                if self.close(cx) {
                    let mut state = self.state.get();
                    state.last_dismissed = Some(*key);
                    self.state.set(state);
                    cx.notify_parent(DialogAction::Dismissed);
                }
                false
            }
            RawCommand::Click { key: Some(key), .. } if *key == self.close => {
                if self.close(cx) {
                    cx.notify_parent(DialogAction::Dismissed);
                }
                true
            }
            _ => false,
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render(cx);
    }
}
