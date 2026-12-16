//! TagInput — 标签输入。
//!
//! flex-wrap 容器 + 已选 Tag 列表 + 末尾 TextInput。
//! 输入回车/逗号/分号 时切成 Tag，点 × 删除。

use crate::dom::{
    AlignItems, Cursor, Element, FlexDirection, FlexWrap, Icon, JustifyContent, Length, NodeData, PointerEvents,
    RawCommand,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::controls::util::font_spec;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, ColorToken, FontToken, RadiusToken, Ramp, SizeToken, TextToken};

#[derive(Debug, Clone)]
pub struct TagInput {
    pub root: Element,
}

impl TagInput {
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let _handle = cx.mount_control(parent, TagInputWidget::new());
        Self { root: _handle.root }
    }
}

pub(crate) struct TagInputWidget {
    root: Element,
    input: Element,
    /// (tag 容器节点, 关闭叉可命中节点) 对；按插入顺序。
    tag_nodes: Vec<(Element, Element)>,
}

impl TagInputWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            input: Element::default(),
            tag_nodes: Vec::new(),
        }
    }

    /// 创建一个标签，返回 `(tag_div, close_div)`，后者是可命中的关闭叉外层，
    /// 将用作 Click key。
    fn create_tag(&mut self, cx: &mut Ctx<'_>, text: String) -> (Element, Element) {
        let theme = cx.theme_shared();
        let font = font_spec(theme.font(FontToken::BodySmall));
        let tag = cx.create(NodeData::Div);
        cx.edit_layout(tag, |layout| {
            layout.direction = FlexDirection::Row;
            layout.wrap = FlexWrap::NoWrap;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Start;
            layout.padding = Edges::new(0.0, 8.0, 0.0, 8.0);
            layout.border = Edges::all(1.0);
            layout.gap = Size::new(4.0, 0.0);
        });
        cx.edit_visual(tag, |visual| {
            visual.background = theme.bg(BgToken::SecondaryComponent);
            visual.border_color = theme.border(BorderToken::Level2);
            visual.corner_radius = Corners::all(theme.radius(RadiusToken::Small));
            visual.cursor = Cursor::Pointer;
        });

        let text_node = cx.create_child(
            tag,
            NodeData::Text {
                content: text.into(),
                font,
            },
        );
        cx.edit_visual(text_node, |visual| visual.color = theme.text(TextToken::Primary));

        // 关闭叉外层：可命中 Div。Icon 叶子不可命中，必须包一层。
        let close = cx.create_child(tag, NodeData::Div);
        cx.edit_layout(close, |layout| {
            layout.direction = FlexDirection::Row;
            layout.padding = Edges::new(2.0, 2.0, 2.0, 2.0);
            layout.border = Edges::all(0.0);
        });
        cx.edit_visual(close, |visual| {
            visual.cursor = Cursor::Pointer;
            visual.pointer_events = PointerEvents::Auto;
        });

        let icon = cx.create_child(
            close,
            NodeData::Icon {
                icon: Icon::Close,
                size: theme.px(SizeToken::Icon),
            },
        );
        cx.edit_visual(icon, |visual| {
            visual.color = theme.text(TextToken::Secondary);
        });

        (tag, close)
    }

    fn remove_tag(&mut self, cx: &mut Ctx<'_>, close_key: Element) {
        if let Some(pos) = self.tag_nodes.iter().position(|(_, c)| *c == close_key) {
            let (tag_div, _close_div) = self.tag_nodes.remove(pos);
            cx.remove(tag_div);
        }
    }
}

impl Widget for TagInputWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.wrap = FlexWrap::Wrap;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Start;
            layout.padding = Edges::new(4.0, 8.0, 4.0, 8.0);
            layout.border = Edges::all(1.0);
            layout.gap = Size::new(4.0, 4.0);
            layout.min_height = Length::px(32.0);
        });
        cx.edit_visual(root, |visual| {
            visual.background = theme.bg(BgToken::Container);
            visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
            visual.border_color = theme.border(BorderToken::Level2);
        });

        let input_font = font_spec(theme.font(FontToken::BodySmall));
        let input = cx.create_child(
            root,
            NodeData::TextInput {
                initial: "".into(),
                placeholder: "".into(),
                font: input_font,
                multiline: false,
                secure: false,
                passive: false,
                ime: true,
                context_menu: false,
                placeholder_color: None,
                selection_color: Some(theme.color(ColorToken::Ramp(Ramp::Brand, 2))),
            },
        );
        cx.edit_layout(input, |layout| {
            layout.direction = FlexDirection::Row;
            layout.flex_grow = 1.0;
            layout.min_width = Length::px(80.0);
        });
        self.root = root;
        self.input = input;
        root
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::TextChanged { key, value, .. } if *key == self.input => {
                let has_sep = value.ends_with(',') || value.ends_with(';') || value.contains('\n');
                if has_sep {
                    let v = value.trim_end_matches([',', ';', '\n', '\r']);
                    let trimmed = v.trim();
                    if !trimmed.is_empty() {
                        let (tag_div, close_div) = self.create_tag(cx, trimmed.to_string());
                        // 标签插到输入框前面，保持正确视觉顺序。
                        cx.insert_before(self.root, tag_div, Some(self.input));
                        self.tag_nodes.push((tag_div, close_div));
                        cx.set_value(self.input, "");
                    }
                }
                true
            }
            RawCommand::Click { key: Some(key), .. } => {
                self.remove_tag(cx, *key);
                true
            }
            _ => false,
        }
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for TagInput {
    fn kind(&self) -> &'static str {
        "<TagInput>"
    }
    fn node(&self) -> Element {
        self.root
    }
}
