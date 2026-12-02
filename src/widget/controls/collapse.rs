//! `collapse` 控件：可展开 / 收起的面板。

use std::any::Any;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, NodeData, PointerEvents,
    RawCommand, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, RadiusToken, TextToken};

/// 折叠面板值句柄；宿主往 `content` 里建自己的子树。
#[derive(Debug, Clone, Copy)]
pub struct Collapse {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    /// 标题行。
    pub header: Element,
    /// 内容容器（收起时只是 `display: none`，子树不删）。
    pub content: Element,
}

enum CollapseMsg {
    Expanded(bool),
}

pub(crate) struct CollapseWidget {
    root: Element,
    header: Element,
    content: Element,
    arrow: Element,
    title: String,
    expanded: bool,
    hovered: bool,
}

impl Collapse {
    /// 在父节点下建一个折叠面板。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str, expanded: bool) -> Self {
        let handle = cx.mount_control(parent, CollapseWidget::new(title, expanded));
        let root = handle.root;
        let children = cx.node(root).expect("折叠面板根节点存在").child_nodes();
        Self {
            id: handle.id,
            root,
            header: children[0],
            content: children[1],
        }
    }

    /// 内容当前是否可见。
    #[must_use]
    pub fn is_expanded(&self, store: &crate::dom::Dom) -> bool {
        store
            .get(self.content)
            .is_some_and(|node| node.style().layout.display != Display::None)
    }

    /// 展开 / 收起（隐藏内容而不删子树）。
    pub fn set_expanded(&self, cx: &mut Ctx<'_>, expanded: bool) {
        cx.tell(self.id, CollapseMsg::Expanded(expanded));
    }
}

impl CollapseWidget {
    fn new(title: &str, expanded: bool) -> Self {
        Self {
            root: Element::default(),
            header: Element::default(),
            content: Element::default(),
            arrow: Element::default(),
            title: title.to_owned(),
            expanded,
            hovered: false,
        }
    }

    fn set_expanded(&mut self, cx: &mut Ctx<'_>, expanded: bool) {
        self.expanded = expanded;
        let mut layout = LayoutStyle::default();
        layout.display = if expanded { Display::Flex } else { Display::None };
        cx.set_layout(self.content, layout);
        cx.set_visual(self.content, VisualStyle::default());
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
        cx.set_visual(self.header, header_visual);

        let mut arrow_visual = VisualStyle::default();
        arrow_visual.color = theme.text(TextToken::Secondary);
        arrow_visual.pointer_events = PointerEvents::None;
        cx.set_layout(self.arrow, LayoutStyle::default());
        cx.set_visual(self.arrow, arrow_visual);
    }
}

impl Widget for CollapseWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Column;
        layout.border = Edges::all(1.0);
        visual.background = theme.bg(BgToken::Container);
        visual.border_color = theme.border(BorderToken::Level1);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let header = cx.create_child(root, NodeData::Div);
        cx.create_child(
            header,
            NodeData::Text {
                content: self.title.clone().into(),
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
        self.root = root;
        self.header = header;
        self.content = content;
        self.arrow = arrow;
        self.set_expanded(cx, self.expanded);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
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
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(key), .. } = command
            && (*key == self.header || *key == self.root)
        {
            self.set_expanded(cx, !self.expanded);
            return true;
        }
        false
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_header(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(CollapseMsg::Expanded(expanded)) = msg.downcast_ref::<CollapseMsg>() else {
            return false;
        };
        self.set_expanded(cx, *expanded);
        true
    }
}
