//! `avatar` 控件：文字头像。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData};
use crate::geom::Corners;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, f64_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{ColorToken, Family, FontToken, RadiusToken, Shade, TextToken};

/// 头像句柄。
#[derive(Debug, Clone, Copy)]
pub struct Avatar {
    /// 根节点。
    pub root: Element,
    /// 文字节点。
    pub label: Element,
}

super::util::impl_widget_handle!(Avatar);

pub(crate) struct AvatarWidget {
    root: Element,
    label: Element,
    size: f64,
}

impl Avatar {
    /// 从 XML 属性创建头像。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let text = util_attr(attrs, "text").unwrap_or("");
        let size = f64_attr(attrs, "size", 40.0);
        Self::build(cx, parent, text, size)
    }

    /// 在父节点下建一个头像，取 `text` 首字符。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str, size: f64) -> Self {
        let handle = cx.mount_control(parent, AvatarWidget::new(size));
        let label = cx
            .node(handle.root)
            .and_then(|node| node.child_nodes().first().copied())
            .expect("头像必须有文字节点");
        cx.set_text(label, initial(text));
        Self {
            root: handle.root,
            label,
        }
    }

    /// 改头像文字（仍取首字符）：直接写文本节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.set_text(self.label, initial(text));
    }
}

fn initial(text: &str) -> Arc<str> {
    Arc::from(text.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_string()))
}

impl AvatarWidget {
    fn new(size: f64) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            size,
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let background = theme.color(ColorToken::Functional(Family::Brand, Shade::Focus));
        let color = theme.text(TextToken::Brand);
        let radius = theme.radius(RadiusToken::Round);
        cx.edit_layout(self.root, |layout| {
            layout.width = Length::px(self.size);
            layout.height = Length::px(self.size);
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Center;
        });
        cx.edit_visual(self.root, |visual| {
            visual.background = background;
            visual.color = color;
            visual.corner_radius = Corners::all(radius);
        });
    }
}

impl Widget for AvatarWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(label, LayoutStyle::default());
        self.root = root;
        self.label = label;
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
impl WidgetHandle for Avatar {
    fn kind(&self) -> &'static str {
        "<Avatar>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        Avatar::set_text(self, cx, value);
    }
}
