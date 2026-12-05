//! `text` 控件：叶子文本原语。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use crate::dom::{Element, FontSpec, NodeData, PointerEvents, TextAlign, TextVerticalAnchor, VisualStyle};
use crate::geom::Color;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::TextToken;

/// 文本叶子句柄。
#[derive(Debug, Clone)]
pub struct Text {
    /// 根节点。
    pub root: Element,
    state: Rc<Cell<TextState>>,
}

super::util::impl_widget_handle!(Text);

/// 文本颜色：token 跟随主题，raw 值保持原样。
#[derive(Debug, Clone, Copy)]
enum TextColor {
    Token(TextToken),
    Value(Color),
}

/// 控件状态：颜色 / 继承 / 命中 / 对齐；文本内容以 DOM 为唯一真源。
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextState {
    color: Option<TextColor>,
    inherit_color: bool,
    pointer_events: Option<PointerEvents>,
    align: Option<TextAlign>,
}

impl Default for TextState {
    fn default() -> Self {
        Self {
            color: None,
            inherit_color: true,
            pointer_events: None,
            align: None,
        }
    }
}

pub(crate) struct TextWidget {
    root: Element,
    state: Rc<Cell<TextState>>,
    font: FontSpec,
}

impl Text {
    /// 在父节点下建一段文本。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, content: impl Into<Arc<str>>, font: FontSpec) -> Self {
        let state = Rc::new(Cell::new(TextState::default()));
        let handle = cx.mount_control(parent, TextWidget::new(Rc::clone(&state), font));
        cx.set_text(handle.root, content);
        Self {
            root: handle.root,
            state,
        }
    }

    /// 换文本：直接写节点。
    pub fn set_text(&self, cx: &mut Ctx<'_>, content: impl Into<Arc<str>>) {
        cx.set_text(self.root, content);
    }

    /// 覆盖视觉样式（调用方只传与文本相关的 `VisualStyle`）。
    pub fn set_visual(&self, cx: &mut Ctx<'_>, visual: VisualStyle) {
        cx.set_visual(self.root, visual);
    }

    /// 用主题 token 设文字色；主题切换时随 `sync` 重新取值。
    pub fn set_color(&self, cx: &mut Ctx<'_>, token: TextToken) {
        let mut state = self.state.get();
        state.color = Some(TextColor::Token(token));
        self.state.set(state);
        TextWidget::render(cx, self.root, state);
    }

    /// 用原始颜色设文字色（错误提示等非 token 场景）。
    pub fn set_color_value(&self, cx: &mut Ctx<'_>, color: Color) {
        let mut state = self.state.get();
        state.color = Some(TextColor::Value(color));
        self.state.set(state);
        TextWidget::render(cx, self.root, state);
    }

    /// 是否继承父级颜色（默认 `true`）。
    pub fn set_inherit_color(&self, cx: &mut Ctx<'_>, inherit: bool) {
        let mut state = self.state.get();
        state.inherit_color = inherit;
        self.state.set(state);
        TextWidget::render(cx, self.root, state);
    }

    /// 命中策略：放进可点击行里的文字应设为 `None`，让点击落到行容器上。
    pub fn set_pointer_events(&self, cx: &mut Ctx<'_>, pointer_events: PointerEvents) {
        let mut state = self.state.get();
        state.pointer_events = Some(pointer_events);
        self.state.set(state);
        TextWidget::render(cx, self.root, state);
    }

    /// 文本对齐。
    pub fn set_align(&self, cx: &mut Ctx<'_>, align: TextAlign) {
        let mut state = self.state.get();
        state.align = Some(align);
        self.state.set(state);
        TextWidget::render(cx, self.root, state);
    }
}

impl TextWidget {
    fn new(state: Rc<Cell<TextState>>, font: FontSpec) -> Self {
        Self {
            root: Element::default(),
            state,
            font,
        }
    }

    /// 只改文本托管的视觉字段，宿主写入的其它字段保持原样。
    fn render(cx: &mut Ctx<'_>, root: Element, state: TextState) {
        let color = match state.color {
            Some(TextColor::Token(token)) => cx.theme().text(token),
            Some(TextColor::Value(color)) => color,
            None => cx.theme().text(TextToken::Primary),
        };
        cx.edit_visual(root, |visual| {
            visual.color = color;
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            visual.inherit_color = state.inherit_color;
            if let Some(pointer_events) = state.pointer_events {
                visual.pointer_events = pointer_events;
            }
            if let Some(align) = state.align {
                visual.text_align = align;
            }
        });
    }
}

impl Widget for TextWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Text {
            content: Arc::from(""),
            font: self.font.clone(),
        });
        self.root = root;
        Self::render(cx, root, self.state.get());
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        Self::render(cx, self.root, self.state.get());
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Text {
    fn kind(&self) -> &'static str {
        "<Text>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        Text::set_text(self, cx, value);
    }
    fn set_color(&mut self, cx: &mut Ctx<'_>, token: TextToken) {
        Text::set_color(self, cx, token);
    }
    fn set_color_value(&mut self, cx: &mut Ctx<'_>, color: Color) {
        Text::set_color_value(self, cx, color);
    }
}
