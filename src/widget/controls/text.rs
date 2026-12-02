//! `text` 控件：叶子文本原语。

use std::any::Any;
use std::sync::Arc;

use crate::dom::{
    Element, FontSpec, LayoutStyle, NodeData, PointerEvents, TextAlign, TextVerticalAnchor, VisualStyle, WidgetId,
};
use crate::geom::Color;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::TextToken;

/// 文本叶子句柄。
#[derive(Debug, Clone, Copy)]
pub struct Text {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

enum TextMsg {
    Content(Arc<str>),
    Visual(Box<VisualStyle>),
    ColorToken(TextToken),
    ColorValue(Color),
    InheritColor(bool),
    PointerEvents(PointerEvents),
    Align(TextAlign),
}

/// 文本颜色：token 跟随主题，raw 值保持原样。
#[derive(Clone, Copy)]
enum TextColor {
    Token(TextToken),
    Value(Color),
}

pub(crate) struct TextWidget {
    root: Element,
    content: Arc<str>,
    font: FontSpec,
    color: Option<TextColor>,
    inherit_color: bool,
    pointer_events: Option<PointerEvents>,
    align: Option<TextAlign>,
}

impl Text {
    /// 在父节点下建一段文本。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, content: impl Into<Arc<str>>, font: FontSpec) -> Self {
        let handle = cx.mount_control(parent, TextWidget::new(content.into(), font));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 换文本。
    pub fn set_text(&self, cx: &mut Ctx<'_>, content: impl Into<Arc<str>>) {
        cx.tell(self.id, TextMsg::Content(content.into()));
    }

    /// 覆盖视觉样式（调用方只传与文本相关的 `VisualStyle`）。
    pub fn set_visual(&self, cx: &mut Ctx<'_>, visual: VisualStyle) {
        cx.tell(self.id, TextMsg::Visual(Box::new(visual)));
    }

    /// 用主题 token 设文字色；主题切换时随 `sync` 重新取值。
    pub fn set_color(&self, cx: &mut Ctx<'_>, token: TextToken) {
        cx.tell(self.id, TextMsg::ColorToken(token));
    }

    /// 用原始颜色设文字色（错误提示等非 token 场景）。
    pub fn set_color_value(&self, cx: &mut Ctx<'_>, color: Color) {
        cx.tell(self.id, TextMsg::ColorValue(color));
    }

    /// 是否继承父级颜色（默认 `true`）。
    pub fn set_inherit_color(&self, cx: &mut Ctx<'_>, inherit: bool) {
        cx.tell(self.id, TextMsg::InheritColor(inherit));
    }

    /// 命中策略：放进可点击行里的文字应设为 `None`，让点击落到行容器上。
    pub fn set_pointer_events(&self, cx: &mut Ctx<'_>, pointer_events: PointerEvents) {
        cx.tell(self.id, TextMsg::PointerEvents(pointer_events));
    }

    /// 文本对齐。
    pub fn set_align(&self, cx: &mut Ctx<'_>, align: TextAlign) {
        cx.tell(self.id, TextMsg::Align(align));
    }
}

impl TextWidget {
    fn new(content: Arc<str>, font: FontSpec) -> Self {
        Self {
            root: Element::default(),
            content,
            font,
            color: None,
            inherit_color: true,
            pointer_events: None,
            align: None,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let mut visual = VisualStyle::default();
        visual.color = match self.color {
            Some(TextColor::Token(token)) => cx.theme().text(token),
            Some(TextColor::Value(color)) => color,
            None => cx.theme().text(TextToken::Primary),
        };
        visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        visual.inherit_color = self.inherit_color;
        if let Some(pointer_events) = self.pointer_events {
            visual.pointer_events = pointer_events;
        }
        if let Some(align) = self.align {
            visual.text_align = align;
        }
        cx.set_layout(self.root, LayoutStyle::default());
        cx.set_visual(self.root, visual);
    }
}

impl Widget for TextWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Text {
            content: Arc::clone(&self.content),
            font: self.font.clone(),
        });
        self.root = root;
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
        let Some(msg) = msg.downcast_ref::<TextMsg>() else {
            return false;
        };
        match msg {
            TextMsg::Content(content) => {
                self.content = Arc::clone(content);
                cx.set_text(self.root, Arc::clone(content));
            }
            TextMsg::Visual(visual) => cx.set_visual(self.root, (**visual).clone()),
            TextMsg::ColorToken(token) => {
                self.color = Some(TextColor::Token(*token));
                self.apply(cx);
            }
            TextMsg::ColorValue(color) => {
                self.color = Some(TextColor::Value(*color));
                self.apply(cx);
            }
            TextMsg::InheritColor(inherit) => {
                self.inherit_color = *inherit;
                self.apply(cx);
            }
            TextMsg::PointerEvents(pointer_events) => {
                self.pointer_events = Some(*pointer_events);
                self.apply(cx);
            }
            TextMsg::Align(align) => {
                self.align = Some(*align);
                self.apply(cx);
            }
        }
        true
    }
}
