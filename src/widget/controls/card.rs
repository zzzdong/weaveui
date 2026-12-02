//! `card` 控件：标题 + 内容区容器。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{Element, FlexDirection, LayoutStyle, NodeData, VisualStyle, WidgetId};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BorderToken, FontToken, RadiusToken, SizeToken};

/// 卡片句柄；宿主往 `body` 里建自己的子树。
#[derive(Debug, Clone, Copy)]
pub struct Card {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    /// 标题节点。
    pub title: Element,
    /// 内容容器。
    pub body: Element,
}

enum CardMsg {
    Title(Arc<str>),
}

pub(crate) struct CardWidget {
    root: Element,
    title: Element,
    body: Element,
    text: Arc<str>,
}

impl Card {
    /// 在父节点下建一张卡片。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, title: &str) -> Self {
        let handle = cx.mount_control(parent, CardWidget::new(Arc::from(title)));
        let root = handle.root;
        let children = cx.node(root).expect("卡片根节点存在").child_nodes();
        Self {
            id: handle.id,
            root,
            title: children[0],
            body: children[1],
        }
    }

    /// 改标题。
    pub fn set_title(&self, cx: &mut Ctx<'_>, title: &str) {
        cx.tell(self.id, CardMsg::Title(Arc::from(title)));
    }
}

impl CardWidget {
    fn new(text: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            title: Element::default(),
            body: Element::default(),
            text,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Column;
        layout.padding = Edges::new(16.0, 24.0, 16.0, 24.0);
        layout.gap = Size::new(0.0, theme.px(SizeToken::Spacer));
        layout.border = Edges::all(1.0);
        visual.background = theme.bg(crate::widget::theme::BgToken::Container);
        visual.border_color = theme.border(BorderToken::Level1);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Medium));
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);

        let mut body = LayoutStyle::default();
        body.flex_grow = 1.0;
        cx.set_layout(self.body, body);
        cx.set_visual(self.body, VisualStyle::default());
    }
}

impl Widget for CardWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let title = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let body = cx.create_child(root, NodeData::Div);
        self.root = root;
        self.title = title;
        self.body = body;
        self.apply(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(CardMsg::Title(text)) = msg.downcast_ref::<CardMsg>() else {
            return false;
        };
        self.text = Arc::clone(text);
        cx.set_text(self.title, Arc::clone(text));
        true
    }
}
