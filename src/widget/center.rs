//! `center` 容器：主轴与交叉轴都居中，其余布局字段可继续配置。

use super::ctx::Ctx;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle};
use crate::geom::{Color, Edges, Size};

/// 居中容器句柄。
#[derive(Debug, Clone)]
pub struct Center {
    /// 根节点。
    pub root: Element,
    layout: LayoutStyle,
    visual: VisualStyle,
}

impl Center {
    /// 在父节点下建一个居中容器（纵向 Flex，两轴居中）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = crate::dom::FlexDirection::Column;
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::Center;
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root, layout, visual }
    }

    /// 子项间隙。
    pub fn with_gap(mut self, cx: &mut Ctx<'_>, gap: f64) -> Self {
        self.layout.gap = Size::new(0.0, gap);
        self.apply(cx);
        self
    }

    /// 固定宽度；`None` 恢复自动。
    pub fn with_width(mut self, cx: &mut Ctx<'_>, width: Option<f64>) -> Self {
        self.layout.width = width.map_or(Length::Auto, Length::px);
        self.apply(cx);
        self
    }

    /// 固定高度；`None` 恢复自动。
    pub fn with_height(mut self, cx: &mut Ctx<'_>, height: Option<f64>) -> Self {
        self.layout.height = height.map_or(Length::Auto, Length::px);
        self.apply(cx);
        self
    }

    /// 在父容器中的放大系数。
    pub fn with_grow(mut self, cx: &mut Ctx<'_>, grow: f64) -> Self {
        self.layout.flex_grow = grow;
        self.apply(cx);
        self
    }

    /// 内边距。
    pub fn with_padding(mut self, cx: &mut Ctx<'_>, padding: Edges) -> Self {
        self.layout.padding = padding;
        self.apply(cx);
        self
    }

    /// 背景色。
    pub fn with_background(mut self, cx: &mut Ctx<'_>, color: Color) -> Self {
        self.visual.background = color;
        self.apply(cx);
        self
    }

    /// 从当前主题重建样式。
    pub fn sync(&self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        cx.set_layout(self.root, self.layout);
        cx.set_visual(self.root, self.visual.clone());
    }
}
