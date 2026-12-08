//! `badge` 控件：数字 / 圆点徽标。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData};
use crate::geom::Corners;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, u32_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{ControlTone, FontToken, RadiusToken};

/// 徽标值句柄。
#[derive(Debug, Clone)]
pub struct Badge {
    /// 根节点。
    pub root: Element,
    label: Element,
    state: Rc<Cell<Option<u32>>>,
}

super::util::impl_widget_handle!(Badge);

pub(crate) struct BadgeWidget {
    root: Element,
    label: Element,
    state: Rc<Cell<Option<u32>>>,
}

impl Badge {
    /// 从 XML 属性创建徽标。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let count = u32_attr(attrs, "count", 0);
        Self::build(cx, parent, Some(count))
    }

    /// 在父节点下建一个徽标；`None` 表示红点。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, count: Option<u32>) -> Self {
        let state = Rc::new(Cell::new(count));
        let handle = cx.mount_control(parent, BadgeWidget::new(Rc::clone(&state)));
        let label = cx
            .node(handle.root)
            .and_then(|node| node.child_nodes().first().copied())
            .expect("徽标必须有文本节点");
        cx.set_text(label, count.map_or_else(String::new, |value| value.to_string()));
        Self {
            root: handle.root,
            label,
            state,
        }
    }

    /// 改写计数；`None` 切回红点。
    pub fn set_count(&self, cx: &mut Ctx<'_>, count: Option<u32>) {
        self.state.set(count);
        cx.set_text(self.label, count.map_or_else(String::new, |value| value.to_string()));
        BadgeWidget::render(cx, self.root, count);
    }
}

impl BadgeWidget {
    fn new(state: Rc<Cell<Option<u32>>>) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            state,
        }
    }

    fn render(cx: &mut Ctx<'_>, root: Element, state: Option<u32>) {
        let theme = cx.theme_shared();
        let colors = theme.tone(ControlTone::Danger);
        let size = if state.is_some() { 18.0 } else { 6.0 };
        let radius = theme.radius(RadiusToken::Round);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Center;
            layout.width = Length::px(size);
            layout.height = Length::px(size);
        });
        cx.edit_visual(root, |visual| {
            visual.background = colors.fill;
            visual.color = colors.on_fill;
            visual.corner_radius = Corners::all(radius);
        });
    }
}

impl Widget for BadgeWidget {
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
impl WidgetHandle for Badge {
    fn kind(&self) -> &'static str {
        "<Badge>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        let count = if value.is_finite() {
            Some(value.max(0.0).round() as u32)
        } else {
            None
        };
        self.set_count(cx, count);
    }
}
