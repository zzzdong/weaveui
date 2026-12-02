//! `checkbox` 控件。

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length, NodeData, Style,
    TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken};
use std::any::Any;
use std::sync::Arc;

/// 复选框值句柄：勾选状态由宿主持有，控件只负责表现。
#[derive(Debug, Clone, Copy)]
pub struct Checkbox {
    id: WidgetId,
    /// 根节点（点击目标）。
    pub root: Element,
    boxed: Element,
}

enum CheckboxMsg {
    Checked(bool),
    Label(Arc<str>),
}

pub(crate) struct CheckboxWidget {
    root: Element,
    boxed: Element,
    label: Element,
    text: Arc<str>,
    marker: Option<Element>,
    checked: bool,
    hovered: bool,
}

impl Checkbox {
    /// 方框节点（样式探针 / 测试用）。
    #[must_use]
    pub fn box_root(&self) -> Element {
        self.boxed
    }

    /// 在父节点下建一个复选框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: impl Into<Arc<str>>, checked: bool) -> Self {
        let handle = cx.mount_control(parent, CheckboxWidget::new(label.into(), checked));
        Self {
            id: handle.id,
            root: handle.root,
            boxed: self_boxed(cx, handle.root),
        }
    }

    /// 写入勾选态。
    pub fn set_checked(&self, cx: &mut Ctx<'_>, checked: bool) {
        cx.tell(self.id, CheckboxMsg::Checked(checked));
    }

    /// 换标签文案。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.id, CheckboxMsg::Label(text.into()));
    }
}

/// 方框是根节点的第一个子节点：控件自己创建，顺序固定。
fn self_boxed(cx: &Ctx<'_>, root: Element) -> Element {
    cx.node(root)
        .and_then(|node| node.child_nodes().first().copied())
        .expect("复选框必须有方框节点")
}

impl CheckboxWidget {
    fn new(label: Arc<str>, checked: bool) -> Self {
        Self {
            root: Element::default(),
            boxed: Element::default(),
            label: Element::default(),
            text: label,
            marker: None,
            checked,
            hovered: false,
        }
    }

    fn box_style(&self, cx: &Ctx<'_>) -> Style {
        let theme = cx.theme();
        let icon = theme.px(SizeToken::Icon);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(icon);
        layout.height = Length::px(icon);
        layout.justify_content = JustifyContent::Center;
        layout.align_items = AlignItems::Center;
        layout.border = Edges::all(1.0);
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        visual.background = if self.checked {
            theme.brand(Shade::Base)
        } else {
            theme.bg(BgToken::Container)
        };
        visual.border_color = if self.checked || self.hovered {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        Style { layout, visual }
    }

    fn apply_box(&self, cx: &mut Ctx<'_>) {
        let parts = self.box_style(cx);
        cx.set_layout(self.boxed, parts.layout);
        cx.set_visual(self.boxed, parts.visual);
    }

    fn write_checked(&mut self, cx: &mut Ctx<'_>, checked: bool) {
        self.checked = checked;
        self.apply_box(cx);
        let icon = cx.theme().px(SizeToken::Icon);
        match (checked, self.marker) {
            (true, None) => {
                let marker = cx.create_child(
                    self.boxed,
                    NodeData::Icon {
                        icon: Icon::Check,
                        size: icon,
                    },
                );
                let mut mark_visual = VisualStyle::default();
                mark_visual.color = cx.theme().text(TextToken::Anti);
                cx.set_layout(marker, LayoutStyle::default());
                cx.set_visual(marker, mark_visual);
                self.marker = Some(marker);
            }
            (false, Some(marker)) => {
                cx.remove(marker);
                self.marker = None;
            }
            _ => {}
        }
    }
}

impl Widget for CheckboxWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(gap, gap);
        visual.cursor = Cursor::Pointer;
        visual.color = theme.text(TextToken::Primary);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let boxed = cx.create_child(root, NodeData::Div);
        let mut text_visual = VisualStyle::default();
        text_visual.inherit_color = true;
        text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(label, LayoutStyle::default());
        cx.set_visual(label, text_visual);

        self.root = root;
        self.boxed = boxed;
        self.label = label;
        self.apply_box(cx);
        self.write_checked(cx, self.checked);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root && event.target != self.boxed {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            _ => return EventFlow::Pass,
        }
        self.apply_box(cx);
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_box(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<CheckboxMsg>() else {
            return false;
        };
        match msg {
            CheckboxMsg::Checked(checked) => self.write_checked(cx, *checked),
            CheckboxMsg::Label(text) => {
                self.text = Arc::clone(text);
                cx.set_text(self.label, Arc::clone(text));
            }
        }
        true
    }
}
