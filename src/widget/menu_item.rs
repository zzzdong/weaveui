//! `menu_item` 控件：一个菜单标题及其下拉浮层。

use std::sync::Arc;

use super::ctx::{Ctx, OverlayHandle};
use super::theme::{BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Element, EventFlow, FlexDirection, LayoutStyle, Length, NodeData, OverlaySpec,
    RawCommand, Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges};

/// 菜单向宿主报告的语义结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItemAction {
    /// 与本控件无关，宿主继续匹配其它命令。
    Ignored,
    /// 触发器开 / 合，菜单已自行处理。
    Toggled,
    /// 选中某一项，菜单已自动收起；业务由宿主执行。
    Selected(usize),
    /// Esc 或点外部关闭，菜单已收起。
    Dismissed,
}

/// 菜单：自己的触发器 + 浮层菜单项。
///
/// 触发器是控件自建的 `Div`（不是按钮），样式由 [`MenuItem::set_trigger_style`] 定制：
/// 菜单栏标题、下拉框、工具按钮都由同一份菜单状态驱动。点开后菜单项是真实节点，
/// 点项自动收起，宿主在 [`MenuItemAction::Selected`] 里执行业务。右键菜单用
/// [`MenuItem::open_at`] 在指针位置打开。
pub struct MenuItem {
    /// 触发器根节点（点它开合菜单）。
    pub root: Element,
    label: Element,
    base_style: Style,
    hover_color: Option<Color>,
    trigger_hovered: bool,
    items: Vec<Arc<str>>,
    popup: Option<MenuItemPopup>,
    hovered: Option<Element>,
    width: f64,
}

struct MenuItemPopup {
    handle: OverlayHandle,
    rows: Vec<Element>,
}

impl MenuItem {
    /// 在父节点下建一个菜单：触发器带 `label`，菜单项来自 `items`。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: impl Into<Arc<str>>, items: &[&str]) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let label_node = cx.create_child(
            root,
            NodeData::Text {
                content: label.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let mut base_layout = LayoutStyle::default();
        let mut base_visual = VisualStyle::default();
        base_layout.direction = FlexDirection::Row;
        base_layout.align_items = AlignItems::Center;
        base_layout.height = Length::px(theme.px(SizeToken::Comp(ControlHeight::M)));
        base_layout.padding = Edges::new(0.0, theme.px(SizeToken::PaddingLr(PaddingLr::S)), 0.0, 0.0);
        base_visual.cursor = Cursor::Pointer;
        base_visual.color = theme.text(TextToken::Primary);
        base_visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        let base_style = Style {
            layout: base_layout,
            visual: base_visual,
        };

        let menu = Self {
            root,
            label: label_node,
            base_style,
            hover_color: None,
            trigger_hovered: false,
            items: items.iter().map(|item| Arc::from(*item)).collect(),
            popup: None,
            hovered: None,
            width: 160.0,
        };
        menu.apply_trigger(cx);
        menu
    }

    /// 改触发器基础样式与悬停底色（`None` 用主题 `ContainerHover`）。
    ///
    /// 菜单栏标题等深色场景用它覆盖默认外观，菜单行为仍由本控件管理。
    pub fn set_trigger_style(&mut self, cx: &mut Ctx<'_>, base: Style, hover: Option<Color>) {
        self.base_style = base;
        self.hover_color = hover;
        self.apply_trigger(cx);
    }

    /// 改触发器文案（shell 选择器等联动场景）。
    pub fn set_label(&mut self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }

    /// 是否展开。
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.popup.is_some()
    }

    /// 点中的是触发器。
    #[must_use]
    pub fn is_trigger(&self, node: Element) -> bool {
        self.root == node
    }

    /// 点中的是第几项（只在展开时有效）。
    #[must_use]
    pub fn item_at(&self, node: Element) -> Option<usize> {
        self.popup.as_ref()?.rows.iter().position(|row| *row == node)
    }

    /// 某一项的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn item_root(&self, index: usize) -> Option<Element> {
        self.popup.as_ref()?.rows.get(index).copied()
    }

    /// 当前浮层的关闭身份（`RawCommand::OverlayDismiss.key`）。
    #[must_use]
    pub fn overlay_key(&self) -> Option<Element> {
        self.popup.as_ref().map(|popup| popup.handle.key)
    }

    /// 开合菜单。
    pub fn toggle(&mut self, cx: &mut Ctx<'_>) {
        if self.popup.is_some() {
            self.close(cx);
        } else {
            self.open(cx);
        }
    }

    /// 锚到触发器下方打开。
    pub fn open(&mut self, cx: &mut Ctx<'_>) {
        self.open_with(cx, OverlaySpec::anchored(self.root));
    }

    /// 在窗口逻辑坐标打开（右键菜单）。
    pub fn open_at(&mut self, cx: &mut Ctx<'_>, x: f64, y: f64) {
        self.open_with(cx, OverlaySpec::at(x, y));
    }

    /// 收起菜单（连内容子树一起删）。
    pub fn close(&mut self, cx: &mut Ctx<'_>) {
        if let Some(popup) = self.popup.take() {
            cx.close_overlay(popup.handle);
        }
        self.hovered = None;
    }

    /// 认领命令：只处理触发器点击、菜单项点击与自己的浮层关闭请求。
    pub fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> MenuItemAction {
        match command {
            RawCommand::Click { key: Some(key), .. } => {
                if self.is_trigger(*key) {
                    self.toggle(cx);
                    MenuItemAction::Toggled
                } else if let Some(index) = self.item_at(*key) {
                    self.close(cx);
                    MenuItemAction::Selected(index)
                } else {
                    MenuItemAction::Ignored
                }
            }
            RawCommand::OverlayDismiss { key, .. } if self.overlay_key() == Some(*key) => {
                self.close(cx);
                MenuItemAction::Dismissed
            }
            _ => MenuItemAction::Ignored,
        }
    }

    /// 处理节点级指针事件：触发器与菜单项都自己管悬停。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target == self.root {
            let hovered = match &event.kind {
                UiEventKind::PointerEnter { .. } => true,
                UiEventKind::PointerLeave { .. } => false,
                _ => return EventFlow::Pass,
            };
            if hovered != self.trigger_hovered {
                self.trigger_hovered = hovered;
                self.apply_trigger(cx);
            }
            return EventFlow::Handled;
        }
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self
                .item_at(event.target)
                .and_then(|index| self.popup.as_ref()?.rows.get(index).copied()),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next == self.hovered {
            return if next.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = next;
        self.apply_rows(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建样式（触发器与已展开的菜单项）。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_trigger(cx);
        self.apply_rows(cx);
    }

    fn apply_trigger(&self, cx: &mut Ctx<'_>) {
        let mut style = self.base_style.clone();
        if self.trigger_hovered || self.popup.is_some() {
            style.visual.background = self
                .hover_color
                .unwrap_or_else(|| cx.theme().bg(BgToken::ContainerHover));
        }
        cx.set_layout(self.root, style.layout);
        cx.set_visual(self.root, style.visual);
    }

    fn open_with(&mut self, cx: &mut Ctx<'_>, spec: OverlaySpec) {
        if self.popup.is_some() || self.items.is_empty() {
            return;
        }
        let theme = cx.theme_shared();
        let handle = cx.open_overlay(spec.gap(4.0).fit_content().dismiss(DismissPolicy::All));

        let mut panel = Style::default();
        panel.layout.direction = FlexDirection::Column;
        panel.layout.width = Length::px(self.width);
        panel.layout.padding = Edges::all(4.0);
        panel.layout.border = Edges::all(1.0);
        panel.visual.background = theme.bg(BgToken::Container);
        panel.visual.border_color = theme.border(BorderToken::Level1);
        panel.visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        {
            let parts = panel;
            cx.set_layout(handle.root, parts.layout);
            cx.set_visual(handle.root, parts.visual);
        }

        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        let mut rows = Vec::with_capacity(self.items.len());
        for item in &self.items {
            let row = cx.create_child(handle.root, NodeData::Div);
            {
                let parts = Self::row_style(&theme, padding, false);
                cx.set_layout(row, parts.layout);
                cx.set_visual(row, parts.visual);
            }
            let text = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(item),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let text_layout = LayoutStyle::default();
            let mut text_visual = VisualStyle::default();
            text_visual.inherit_color = true;
            text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(text, text_layout);
            cx.set_visual(text, text_visual.clone());
            rows.push(row);
        }
        self.popup = Some(MenuItemPopup { handle, rows });
    }

    fn row_style(theme: &super::theme::UiTheme, padding: f64, hovered: bool) -> Style {
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.height = Length::px(32.0);
        layout.padding = Edges::new(0.0, padding, 0.0, padding);
        visual.cursor = Cursor::Pointer;
        visual.color = theme.text(TextToken::Primary);
        // 未悬停时保持透明，让浮层面板底色透上来。
        if hovered {
            visual.background = theme.bg(BgToken::ContainerHover);
        }
        Style { layout, visual }
    }

    fn apply_rows(&self, cx: &mut Ctx<'_>) {
        let Some(popup) = &self.popup else {
            return;
        };
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::M));
        for row in &popup.rows {
            {
                let parts = Self::row_style(&theme, padding, self.hovered == Some(*row));
                cx.set_layout(*row, parts.layout);
                cx.set_visual(*row, parts.visual);
            }
        }
    }
}
