//! `tag` 控件。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, TextVerticalAnchor};
use crate::geom::{Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{ControlHeight, ControlTone, FontToken, PaddingLr, RadiusToken, SizeToken};

/// 浅底标签值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Tag {
    /// 根节点。
    pub root: Element,
    /// 文本子节点（外部探针用）。
    pub label: Element,
}

super::util::impl_widget_handle!(Tag);

pub(crate) struct TagWidget {
    root: Element,
    label: Element,
    tone: ControlTone,
}

impl Tag {
    /// 从 XML 属性创建标签。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let text = util_attr(attrs, "text").unwrap_or("");
        let tone = util_attr(attrs, "tone").map(tone_of).unwrap_or_default();
        Self::build(cx, parent, text, tone)
    }

    /// 在父节点下建一个浅底标签。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>, tone: ControlTone) -> Self {
        let handle = cx.mount_control(parent, TagWidget::new(tone));
        let label = first_text(cx, handle.root);
        cx.set_text(label, text);
        Self {
            root: handle.root,
            label,
        }
    }

    /// 换文案：直接写文本节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }
}

fn first_text(cx: &Ctx<'_>, root: Element) -> Element {
    cx.node(root)
        .and_then(|node| node.child_nodes().first().copied())
        .expect("标签必须有文本节点")
}

#[cfg(feature = "markup")]
fn tone_of(value: &str) -> ControlTone {
    match value {
        "default" => ControlTone::Default,
        "primary" => ControlTone::Primary,
        "danger" => ControlTone::Danger,
        "success" => ControlTone::Success,
        "warning" => ControlTone::Warning,
        _ => ControlTone::Default,
    }
}

impl TagWidget {
    fn new(tone: ControlTone) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            tone,
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let palette = theme.tone(self.tone);
        let height = theme.px(SizeToken::Comp(ControlHeight::Xs));
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        let radius = theme.radius(RadiusToken::Default);
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.padding = Edges::new(0.0, padding, 0.0, padding);
            layout.height = Length::px(height);
        });
        cx.edit_visual(self.root, |visual| {
            visual.background = palette.light;
            visual.corner_radius = Corners::all(radius);
        });
        cx.edit_visual(self.label, |visual| {
            visual.color = palette.on_light;
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        });
    }
}

impl Widget for TagWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodySmall)),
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
impl WidgetHandle for Tag {
    fn kind(&self) -> &'static str {
        "<Tag>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        Tag::set_text(self, cx, value);
    }
}
