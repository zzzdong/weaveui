//! `statistic` 控件：统计数值（标签 + 大号数字）。

use super::ctx::Ctx;
use super::theme::{FontToken, TextToken};
use super::util::font_spec;
use crate::dom::{Element, FlexDirection, FontSpec, LayoutStyle, NodeData, VisualStyle};
use crate::geom::Size;

/// 统计值句柄。
pub struct Statistic {
    /// 根节点。
    pub root: Element,
    value: Element,
}

impl Statistic {
    /// 在父节点下建一个统计值。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: &str, value: &str) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Column;
        layout.gap = Size::new(0.0, 4.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let label_node = cx.create_child(
            root,
            NodeData::Text {
                content: label.into(),
                font: font_spec(theme.font(FontToken::BodySmall)),
            },
        );
        let label_layout = LayoutStyle::default();
        let mut label_visual = VisualStyle::default();
        label_visual.color = theme.text(TextToken::Secondary);
        cx.set_layout(label_node, label_layout);
        cx.set_visual(label_node, label_visual.clone());

        let display_font = FontSpec {
            size: 28.0,
            weight: 600,
            ..FontSpec::default()
        };
        let value = cx.create_child(
            root,
            NodeData::Text {
                content: value.into(),
                font: display_font,
            },
        );
        Self { root, value }
    }

    /// 更新数值。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: &str) {
        cx.set_text(self.value, value);
    }
}
