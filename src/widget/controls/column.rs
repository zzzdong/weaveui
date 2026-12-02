//! `column` 控件。

use super::container::{ContainerDelta, ContainerWidget, patch_existing};
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, VisualStyle};
use crate::geom::{Color, Edges, Size};
use crate::widget::ctx::Ctx;
use crate::widget::theme::BgToken;

/// 纵向容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Column {
    id: crate::dom::WidgetId,
    /// 根节点。
    pub root: Element,
}

super::util::impl_widget_handle!(Column);

impl Column {
    /// 在父节点下建一个纵向容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, padding: f64) -> Self {
        let mut layout = LayoutStyle::default();
        layout.direction = crate::dom::FlexDirection::Column;
        layout.padding = Edges::all(padding);
        let mut visual = VisualStyle::default();
        visual.background = cx.theme().bg(BgToken::Container);
        let handle = ContainerWidget::new(layout, visual)
            .theme_bg(BgToken::Container)
            .mount(cx, parent);
        let root = handle.root;
        Self { id: handle.id, root }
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

    /// 主轴（纵向）间隙。
    pub fn with_gap(self, cx: &mut Ctx<'_>, gap: f64) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                gap: Some(Size::new(0.0, gap)),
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

    /// 交叉轴（水平）对齐。
    pub fn with_align(self, cx: &mut Ctx<'_>, align: AlignItems) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                align_items: Some(align),
                ..ContainerDelta::default()
            },
        )
    }

    /// 主轴（纵向）分配。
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

    /// 光标。
    pub fn with_cursor(self, cx: &mut Ctx<'_>, cursor: crate::dom::Cursor) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                cursor: Some(cursor),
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
}
