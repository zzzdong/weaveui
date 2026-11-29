//! `collapse` 控件：可展开 / 收起的面板。

use super::ctx::Ctx;
use super::theme::{BgToken, BorderToken, FontToken, RadiusToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, NodeData, PointerEvents,
    RawCommand, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges};

/// 折叠面板句柄；宿主往 `content` 里建自己的子树。
pub struct Collapse {
    /// 根节点。
    pub root: Element,
    /// 标题行。
    pub header: Element,
    /// 内容容器（收起时只是 `display: none`，子树不删）。
    pub content: Element,
    arrow: Element,
    expanded: bool,
    hovered: bool,
}

impl Collapse {
    /// 在父节点下建一个折叠面板。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str, expanded: bool) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Column;
        layout.border = Edges::all(1.0);
        visual.background = theme.bg(BgToken::Container);
        visual.border_color = theme.border(BorderToken::Level1);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let header = cx.create_child(root, NodeData::Div);
        cx.create_child(
            header,
            NodeData::Text {
                content: title.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let arrow = cx.create_child(
            header,
            NodeData::Icon {
                icon: Icon::ChevronDown,
                size: 16.0,
            },
        );
        let content = cx.create_child(root, NodeData::Div);

        let mut panel = Self {
            root,
            header,
            content,
            arrow,
            expanded: false,
            hovered: false,
        };
        panel.set_expanded(cx, expanded);
        panel
    }

    /// 是否展开。
    #[must_use]
    pub const fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// 展开 / 收起（隐藏内容而不删子树）。
    pub fn set_expanded(&mut self, cx: &mut Ctx<'_>, expanded: bool) {
        self.expanded = expanded;
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.display = if expanded { Display::Flex } else { Display::None };
        cx.set_layout(self.content, layout);
        cx.set_visual(self.content, visual.clone());
        self.apply_header(cx);
    }

    /// 认领标题点击。
    pub fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(key), .. } = command
            && (*key == self.header || *key == self.root)
        {
            self.set_expanded(cx, !self.expanded);
            return true;
        }
        false
    }

    /// 节点级指针事件（标题悬停）。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.header {
            return EventFlow::Pass;
        }
        let hovered = match &event.kind {
            UiEventKind::PointerEnter { .. } => true,
            UiEventKind::PointerLeave { .. } => false,
            _ => return EventFlow::Pass,
        };
        if hovered != self.hovered {
            self.hovered = hovered;
            self.apply_header(cx);
        }
        EventFlow::Handled
    }

    /// 从当前主题重建样式。
    pub fn sync(&self, cx: &mut Ctx<'_>) {
        self.apply_header(cx);
    }

    fn apply_header(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut header_layout = LayoutStyle::default();
        let mut header_visual = VisualStyle::default();
        header_layout.direction = FlexDirection::Row;
        header_layout.align_items = AlignItems::Center;
        header_layout.justify_content = JustifyContent::SpaceBetween;
        header_layout.padding = Edges::new(10.0, 12.0, 10.0, 12.0);
        if self.hovered {
            header_visual.background = theme.bg(BgToken::ContainerHover);
        }
        cx.set_layout(self.header, header_layout);
        cx.set_visual(self.header, header_visual.clone());

        let arrow_layout = LayoutStyle::default();

        let mut arrow_visual = VisualStyle::default();
        arrow_visual.color = theme.text(TextToken::Secondary);
        arrow_visual.pointer_events = PointerEvents::None;
        cx.set_layout(self.arrow, arrow_layout);
        cx.set_visual(self.arrow, arrow_visual.clone());
    }
}
