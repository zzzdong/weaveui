//! `space` 控件：可配置方向的间隔容器。

use super::ctx::Ctx;
use crate::dom::{AlignItems, Element, FlexDirection, JustifyContent, LayoutStyle, NodeData, VisualStyle};
use crate::geom::Size;

/// 间隔容器句柄。
#[derive(Debug, Clone)]
pub struct Space {
    /// 根节点。
    pub root: Element,
    layout: LayoutStyle,
    visual: VisualStyle,
}

impl Space {
    /// 在父节点下建一个容器，主轴方向由 `direction` 决定。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, direction: FlexDirection, gap: f64) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = direction;
        layout.gap = Size::new(gap, gap);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root, layout, visual }
    }

    /// 交叉轴对齐。
    pub fn with_align(mut self, cx: &mut Ctx<'_>, align: AlignItems) -> Self {
        self.layout.align_items = align;
        self.apply(cx);
        self
    }

    /// 主轴分配。
    pub fn with_justify(mut self, cx: &mut Ctx<'_>, justify: JustifyContent) -> Self {
        self.layout.justify_content = justify;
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
