//! `badge` 控件：数字 / 圆点徽标。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle, WidgetId};
use crate::geom::Corners;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{ControlTone, FontToken, RadiusToken};

/// 徽标值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Badge {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

enum BadgeMsg {
    Count(Option<u32>),
}

pub(crate) struct BadgeWidget {
    root: Element,
    label: Element,
    text: Arc<str>,
    dot: bool,
}

impl Badge {
    /// 在父节点下建一个徽标；`None` 表示红点。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, count: Option<u32>) -> Self {
        let handle = cx.mount_control(parent, BadgeWidget::new(count));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 改写计数；`None` 切回红点。
    pub fn set_count(&self, cx: &mut Ctx<'_>, count: Option<u32>) {
        cx.tell(self.id, BadgeMsg::Count(count));
    }
}

impl BadgeWidget {
    fn new(count: Option<u32>) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            text: count.map_or_else(|| "".into(), |value| value.to_string().into()),
            dot: count.is_none(),
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let colors = theme.tone(ControlTone::Danger);
        let size = if self.dot { 6.0 } else { 18.0 };
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = crate::dom::FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::Center;
        layout.width = Length::px(size);
        layout.height = Length::px(size);
        visual.background = colors.fill;
        visual.color = colors.on_fill;
        visual.corner_radius = Corners::all(theme.radius(RadiusToken::Round));
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
    }
}

impl Widget for BadgeWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.text),
                font: font_spec(theme.font(FontToken::BodySmall)),
            },
        );
        self.root = root;
        self.label = label;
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
        let Some(BadgeMsg::Count(count)) = msg.downcast_ref::<BadgeMsg>() else {
            return false;
        };
        self.dot = count.is_none();
        self.text = count.map_or_else(|| "".into(), |value| value.to_string().into());
        cx.set_text(self.label, Arc::clone(&self.text));
        self.apply(cx);
        true
    }
}
