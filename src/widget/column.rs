//! `column` 控件。

use super::ctx::Ctx;
use super::theme::BgToken;
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle};
use crate::geom::{Color, Edges, Size};

/// 纵向容器句柄：布局字段与视觉字段分开持有，改完即写回 DOM。
#[derive(Debug, Clone)]
pub struct Column {
    /// 根节点。
    pub root: Element,
    layout: LayoutStyle,
    visual: VisualStyle,
}

impl Column {
    /// 在父节点下建一个纵向容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, padding: f64) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.direction = crate::dom::FlexDirection::Column;
        layout.padding = Edges::all(padding);
        visual.background = cx.theme().bg(BgToken::Container);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root, layout, visual }
    }

    /// 链式加入一个子控件：`f` 拿到当前容器作为父节点。
    pub fn child<T>(self, cx: &mut Ctx<'_>, f: impl FnOnce(&mut Ctx<'_>, Element) -> T) -> Self {
        f(cx, self.root);
        self
    }

    /// 链式加入一个已建好的节点。
    pub fn child_element(self, cx: &mut Ctx<'_>, child: Element) -> Self {
        cx.append(self.root, child);
        self
    }

    /// 主轴（纵向）间隙。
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

    /// 内边距。
    pub fn with_padding(mut self, cx: &mut Ctx<'_>, padding: Edges) -> Self {
        self.layout.padding = padding;
        self.apply(cx);
        self
    }

    /// 交叉轴（水平）对齐。
    pub fn with_align(mut self, cx: &mut Ctx<'_>, align: AlignItems) -> Self {
        self.layout.align_items = align;
        self.apply(cx);
        self
    }

    /// 主轴（纵向）分配。
    pub fn with_justify(mut self, cx: &mut Ctx<'_>, justify: JustifyContent) -> Self {
        self.layout.justify_content = justify;
        self.apply(cx);
        self
    }

    /// 在父容器中的放大系数。
    pub fn with_grow(mut self, cx: &mut Ctx<'_>, grow: f64) -> Self {
        self.layout.flex_grow = grow;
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
