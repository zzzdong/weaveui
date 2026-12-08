//! `empty` 控件：空状态插画与说明。

use std::sync::Arc;

use super::util::font_spec;
#[cfg(feature = "markup")]
use super::util::{Attrs, attr as util_attr};
use crate::dom::{AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents};
use crate::geom::{Edges, Size};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{FontToken, TextToken};

/// 空状态句柄。
#[derive(Debug, Clone, Copy)]
pub struct Empty {
    /// 根节点。
    pub root: Element,
    /// 说明节点。
    pub text: Element,
}

super::util::impl_widget_handle!(Empty);

pub(crate) struct EmptyWidget {
    root: Element,
    icon: Element,
    text: Element,
}

impl Empty {
    /// 在父节点下建一个空状态。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let handle = cx.mount_control(parent, EmptyWidget::new());
        let text_node = {
            let children = cx.node(handle.root).expect("空状态根节点存在").child_nodes();
            children[1]
        };
        cx.set_text(text_node, text);
        Self {
            root: handle.root,
            text: text_node,
        }
    }

    /// markup 构建入口：从 `text` attr 读。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let text = util_attr(attrs, "text").unwrap_or("");
        Self::build(cx, parent, text)
    }

    /// 换说明文案：直接写文本节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.set_text(self.text, text);
    }
}

impl EmptyWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            icon: Element::default(),
            text: Element::default(),
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let icon_color = theme.text(TextToken::Placeholder);
        let text_color = theme.text(TextToken::Secondary);
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.align_items = AlignItems::Center;
            layout.padding = Edges::all(24.0);
            layout.gap = Size::new(0.0, 8.0);
        });
        cx.edit_visual(self.icon, |visual| {
            visual.color = icon_color;
            visual.pointer_events = PointerEvents::None;
        });
        cx.edit_visual(self.text, |visual| visual.color = text_color);
    }
}

impl Widget for EmptyWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::InfoCircle,
                size: 48.0,
            },
        );
        let text = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(icon, LayoutStyle::default());
        cx.set_layout(text, LayoutStyle::default());
        self.root = root;
        self.icon = icon;
        self.text = text;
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
impl WidgetHandle for Empty {
    fn kind(&self) -> &'static str {
        "<Empty>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        Empty::set_text(self, cx, value);
    }
}
