//! `badge` 控件：数字 / 圆点徽标。

use std::sync::Arc;

use super::ctx::Ctx;
use super::theme::{ControlTone, FontToken, RadiusToken};
use super::util::font_spec;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle};
use crate::geom::Corners;

/// 徽标句柄。
pub struct Badge {
    /// 根节点。
    pub root: Element,
    label: Element,
    dot: bool,
}

impl Badge {
    /// 在父节点下建一个徽标；`None` 表示红点。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, count: Option<u32>) -> Self {
        let theme = cx.theme_shared();
        let dot = count.is_none();
        let root = cx.create_child(parent, NodeData::Div);
        let content: Arc<str> = count.map_or_else(|| "".into(), |value| value.to_string().into());
        let label = cx.create_child(
            root,
            NodeData::Text {
                content,
                font: font_spec(theme.font(FontToken::BodySmall)),
            },
        );
        let badge = Self { root, label, dot };
        badge.apply(cx);
        badge
    }

    /// 改写计数；`None` 切回红点。
    pub fn set_count(&mut self, cx: &mut Ctx<'_>, count: Option<u32>) {
        self.dot = count.is_none();
        let content: Arc<str> = count.map_or_else(|| "".into(), |value| value.to_string().into());
        cx.set_text(self.label, content);
        self.apply(cx);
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
        cx.set_visual(self.root, visual.clone());
    }
}
