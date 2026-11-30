//! `grid` 容器：简易 Grid 的 retained 控件封装。

use super::ctx::Ctx;
use super::theme::BgToken;
use crate::dom::{
    AlignItems, Display, Element, GridTrackSize, GridTracks, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle,
};
use crate::geom::{Color, Edges, Size};

/// Grid 容器句柄：只持有根节点与当前声明，子项仍由组件经 `Ctx` 直接创建。
#[derive(Debug, Clone)]
pub struct Grid {
    /// 根节点。
    pub root: Element,
    layout: LayoutStyle,
    visual: VisualStyle,
}

impl Grid {
    /// 在父节点下建一个 Grid 容器；列轨道用 `px / fr / auto` 声明。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, columns: &[GridTrackSize]) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        let mut grid = Self::configure(cx, root, columns);
        grid.visual.background = cx.theme().bg(BgToken::Container);
        grid.apply(cx);
        grid
    }

    /// 把已有节点配置成 Grid 容器（retained 表单常需要复用固定根节点）。
    ///
    /// 读-改-写：保留调用方已经设好的宽高 / 内边距 / gap / 背景，只改 display 与轨道。
    pub fn configure(cx: &mut Ctx<'_>, root: Element, columns: &[GridTrackSize]) -> Self {
        let (mut layout, visual) = cx
            .node(root)
            .map(|node| (*node.layout_style(), node.visual().clone()))
            .unwrap_or((LayoutStyle::default(), VisualStyle::default()));
        layout.display = Display::Grid;
        layout.grid_columns = GridTracks::new(columns);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());
        Self { root, layout, visual }
    }

    /// 链式加入一个子控件：`f` 拿到当前 Grid 作为父节点。
    pub fn child<T>(self, cx: &mut Ctx<'_>, f: impl FnOnce(&mut Ctx<'_>, Element) -> T) -> Self {
        f(cx, self.root);
        self
    }

    /// 链式加入一个已建好的节点。
    pub fn child_element(self, cx: &mut Ctx<'_>, child: Element) -> Self {
        cx.append(self.root, child);
        self
    }

    /// 替换列轨道。
    pub fn set_columns(&mut self, cx: &mut Ctx<'_>, columns: &[GridTrackSize]) {
        self.layout.grid_columns = GridTracks::new(columns);
        self.apply(cx);
    }

    /// 行列间距：`width` 是列间距，`height` 是行间距。
    pub fn with_gap(mut self, cx: &mut Ctx<'_>, column: f64, row: f64) -> Self {
        self.layout.gap = Size::new(column, row);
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

    /// 格内交叉轴对齐；默认拉伸填满格子。
    pub fn with_align(mut self, cx: &mut Ctx<'_>, align: AlignItems) -> Self {
        self.layout.align_items = align;
        self.apply(cx);
        self
    }

    /// 轨道整体在容器内的对齐。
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

    /// 设置直接子项的跨度；行优先自动放置时会跳过已占用格。
    pub fn span(cx: &mut Ctx<'_>, node: Element, columns: u16, rows: u16) {
        cx.edit_layout(node, |layout| {
            layout.grid_item.column_span = columns.max(1);
            layout.grid_item.row_span = rows.max(1);
        });
    }

    /// 跨整行（当前列轨道数）的便捷写法。
    pub fn span_all(cx: &mut Ctx<'_>, node: Element, columns: u16) {
        Self::span(cx, node, columns.max(1), 1);
    }

    /// 链式设置刚加入子项的跨度。
    pub fn span_child(self, cx: &mut Ctx<'_>, node: Element, columns: u16, rows: u16) -> Self {
        Self::span(cx, node, columns, rows);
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
