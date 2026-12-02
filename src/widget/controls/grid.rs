//! `grid` 容器：简易 Grid 的 retained 控件封装。

use super::container::{ContainerDelta, ContainerWidget, patch_existing};
use crate::dom::{AlignItems, Element, GridTrackSize, GridTracks, JustifyContent, LayoutStyle, Length, VisualStyle};
use crate::geom::{Color, Edges, Size};
use crate::widget::ctx::Ctx;
use crate::widget::theme::BgToken;

/// Grid 容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Grid {
    id: crate::dom::WidgetId,
    /// 根节点。
    pub root: Element,
}

super::util::impl_widget_handle!(Grid);

impl Grid {
    /// 在父节点下建一个 Grid 容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, columns: &[GridTrackSize]) -> Self {
        let mut layout = LayoutStyle::default();
        layout.display = crate::dom::Display::Grid;
        layout.grid_columns = GridTracks::new(columns);
        let mut visual = VisualStyle::default();
        visual.background = cx.theme().bg(BgToken::Container);
        let handle = ContainerWidget::new(layout, visual)
            .theme_bg(BgToken::Container)
            .mount(cx, parent);
        let root = handle.root;
        Self { id: handle.id, root }
    }

    /// 把已有节点配置成 Grid 容器（工具路径，不进入 `WidgetTree`）。
    pub fn configure(cx: &mut Ctx<'_>, root: Element, columns: &[GridTrackSize]) -> Self {
        patch_existing(
            cx,
            root,
            &ContainerDelta {
                grid_columns: Some(GridTracks::new(columns)),
                ..ContainerDelta::default()
            },
        );
        // 工具路径不挂新实例：节点仍归当前 Widget，句柄复用它的 id。
        Self {
            id: cx.widget_id(),
            root,
        }
    }

    /// 链式加入一个子控件。
    pub fn child<T>(self, cx: &mut Ctx<'_>, f: impl FnOnce(&mut Ctx<'_>, Element) -> T) -> Self {
        f(cx, self.root);
        self
    }

    /// 链式加入一个已建好的节点。
    pub fn child_element(self, cx: &mut Ctx<'_>, child: Element) -> Self {
        cx.append(self.root, child);
        self
    }

    fn apply(self, cx: &mut Ctx<'_>, delta: ContainerDelta) -> Self {
        patch_existing(cx, self.root, &delta);
        self
    }

    /// 替换列轨道。
    pub fn set_columns(&mut self, cx: &mut Ctx<'_>, columns: &[GridTrackSize]) {
        let me = *self;
        me.apply(
            cx,
            ContainerDelta {
                grid_columns: Some(GridTracks::new(columns)),
                ..ContainerDelta::default()
            },
        );
    }

    /// 行列间距。
    pub fn with_gap(self, cx: &mut Ctx<'_>, column: f64, row: f64) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                gap: Some(Size::new(column, row)),
                ..ContainerDelta::default()
            },
        )
    }

    /// 固定宽度。
    pub fn with_width(self, cx: &mut Ctx<'_>, width: Option<f64>) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                width: Some(width.map_or(Length::Auto, Length::px)),
                ..ContainerDelta::default()
            },
        )
    }

    /// 固定高度。
    pub fn with_height(self, cx: &mut Ctx<'_>, height: Option<f64>) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                height: Some(height.map_or(Length::Auto, Length::px)),
                ..ContainerDelta::default()
            },
        )
    }

    /// 内边距。
    pub fn with_padding(self, cx: &mut Ctx<'_>, padding: Edges) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                padding: Some(padding),
                ..ContainerDelta::default()
            },
        )
    }

    /// 格内交叉轴对齐。
    pub fn with_align(self, cx: &mut Ctx<'_>, align: AlignItems) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                align_items: Some(align),
                ..ContainerDelta::default()
            },
        )
    }

    /// 轨道整体对齐。
    pub fn with_justify(self, cx: &mut Ctx<'_>, justify: JustifyContent) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                justify_content: Some(justify),
                ..ContainerDelta::default()
            },
        )
    }

    /// 放大系数。
    pub fn with_grow(self, cx: &mut Ctx<'_>, grow: f64) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                flex_grow: Some(grow),
                ..ContainerDelta::default()
            },
        )
    }

    /// 背景色。
    pub fn with_background(self, cx: &mut Ctx<'_>, color: Color) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                background: Some(color),
                ..ContainerDelta::default()
            },
        )
    }

    /// 设置直接子项的跨度。
    pub fn span(cx: &mut Ctx<'_>, node: Element, columns: u16, rows: u16) {
        let mut layout = cx.node(node).map_or_else(Default::default, |node| *node.layout_style());
        layout.grid_item.column_span = columns.max(1);
        layout.grid_item.row_span = rows.max(1);
        cx.set_layout(node, layout);
    }

    /// 跨整行。
    pub fn span_all(cx: &mut Ctx<'_>, node: Element, columns: u16) {
        Self::span(cx, node, columns.max(1), 1);
    }

    /// 链式设置刚加入子项的跨度。
    pub fn span_child(self, cx: &mut Ctx<'_>, node: Element, columns: u16, rows: u16) -> Self {
        Self::span(cx, node, columns, rows);
        self
    }
}
