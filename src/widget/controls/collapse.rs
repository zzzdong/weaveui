//! `collapse` 控件：可展开 / 收起的面板。
//!
//! 展开态住在 DOM：内容容器的 `display` 就是唯一真源，收起只隐藏、不删子树。

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
#[cfg(feature = "markup")]
use crate::dom::Dom;
use crate::dom::{
    AlignItems, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, NodeData, PointerEvents, RawCommand,
    UiEvent, UiEventKind,
};
use crate::geom::{Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, bool_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, RadiusToken, TextToken};

/// 折叠面板值句柄；宿主往 `content` 里建自己的子树。
#[derive(Debug, Clone, Copy)]
pub struct Collapse {
    /// 根节点。
    pub root: Element,
    /// 标题行。
    pub header: Element,
    /// 内容容器（收起时只是 `display: none`，子树不删）。
    pub content: Element,
}

super::util::impl_widget_handle!(Collapse);

pub(crate) struct CollapseWidget {
    root: Element,
    header: Element,
    content: Element,
    arrow: Element,
    title: String,
    hovered: bool,
}

impl Collapse {
    /// 从 XML 属性创建折叠面板。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let title = util_attr(attrs, "title").unwrap_or("");
        let expanded = bool_attr(attrs, "expanded", false);
        Self::build(cx, parent, title, expanded)
    }

    /// 在父节点下建一个折叠面板。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str, expanded: bool) -> Self {
        let handle = cx.mount_control(parent, CollapseWidget::new(title));
        let (header, content) = {
            let children = cx.node(handle.root).expect("折叠面板根节点存在").child_nodes();
            (children[0], children[1])
        };
        cx.edit_layout(content, |layout| {
            layout.display = if expanded { Display::Flex } else { Display::None };
        });
        Self {
            root: handle.root,
            header,
            content,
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
        cx.edit_layout(self.content, |layout| {
            layout.display = if expanded { Display::Flex } else { Display::None };
        });
    }
}

impl CollapseWidget {
    fn new(title: &str) -> Self {
        Self {
            root: Element::default(),
            header: Element::default(),
            content: Element::default(),
            arrow: Element::default(),
            title: title.to_owned(),
            hovered: false,
        }
    }

    fn apply_header(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let hover = theme.bg(BgToken::ContainerHover);
        let arrow_color = theme.text(TextToken::Secondary);
        cx.edit_layout(self.header, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::SpaceBetween;
            layout.padding = Edges::new(10.0, 12.0, 10.0, 12.0);
        });
        cx.edit_visual(self.header, |visual| {
            visual.background = if self.hovered {
                hover
            } else {
                crate::geom::Color::TRANSPARENT
            };
        });
        cx.edit_visual(self.arrow, |visual| {
            visual.color = arrow_color;
            visual.pointer_events = PointerEvents::None;
        });
    }

    fn expanded(&self, cx: &Ctx<'_>) -> bool {
        cx.node(self.content)
            .is_some_and(|node| node.layout_style().display != Display::None)
    }
}

impl Widget for CollapseWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let radius = theme.radius(RadiusToken::Medium);
        let background = theme.bg(BgToken::Container);
        let border = theme.border(BorderToken::Level1);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(root, |visual| {
            visual.background = background;
            visual.border_color = border;
            visual.corner_radius = Corners::all(radius);
        });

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
        self.apply_header(cx);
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
            let expanded = !self.expanded(cx);
            cx.edit_layout(self.content, |layout| {
                layout.display = if expanded { Display::Flex } else { Display::None };
            });
            return true;
        }
        false
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_header(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Collapse {
    fn kind(&self) -> &'static str {
        "<Collapse>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn content_parent(&self) -> Element {
        self.content
    }
    fn is_expanded(&self, store: &Dom) -> Option<bool> {
        Some(Collapse::is_expanded(self, store))
    }
}
