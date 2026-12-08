//! `card` 控件：标题 + 内容区容器。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{Element, FlexDirection, NodeData};
use crate::geom::{Corners, Edges, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, RadiusToken, ShadowToken, SizeToken};

/// 卡片句柄；宿主往 `body` 里建自己的子树。
#[derive(Debug, Clone, Copy)]
pub struct Card {
    /// 根节点。
    pub root: Element,
    /// 标题节点。
    pub title: Element,
    /// 内容容器。
    pub body: Element,
}

super::util::impl_widget_handle!(Card);

pub(crate) struct CardWidget {
    root: Element,
    title: Element,
    body: Element,
}

impl Card {
    /// 从 XML 属性创建卡片。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let title = util_attr(attrs, "title").unwrap_or("");
        Self::build(cx, parent, title)
    }

    /// 在父节点下建一张卡片。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str) -> Self {
        let handle = cx.mount_control(parent, CardWidget::new());
        let (title_node, body) = {
            let children = cx.node(handle.root).expect("卡片根节点存在").child_nodes();
            (children[0], children[1])
        };
        cx.set_text(title_node, title);
        Self {
            root: handle.root,
            title: title_node,
            body,
        }
    }

    /// 改标题：直接写文本节点。
    pub fn set_title(&self, cx: &mut Ctx<'_>, title: &str) {
        cx.set_text(self.title, title);
    }
}

impl CardWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            title: Element::default(),
            body: Element::default(),
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let gap = theme.px(SizeToken::Spacer);
        let background = theme.bg(BgToken::Container);
        let border = theme.border(BorderToken::Level1);
        let radius = theme.radius(RadiusToken::Medium);
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.padding = Edges::new(16.0, 24.0, 16.0, 24.0);
            layout.gap = Size::new(0.0, gap);
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(self.root, |visual| {
            visual.background = background;
            visual.border_color = border;
            visual.corner_radius = Corners::all(radius);
            visual.shadow = Some(theme.shadow(ShadowToken::One));
        });
        cx.edit_layout(self.body, |layout| layout.flex_grow = 1.0);
    }
}

impl Widget for CardWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let title = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let body = cx.create_child(root, NodeData::Div);
        self.root = root;
        self.title = title;
        self.body = body;
        self.render(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Card {
    fn kind(&self) -> &'static str {
        "<Card>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn content_parent(&self) -> Element {
        self.body
    }
}
