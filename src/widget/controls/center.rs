//! `center` 容器。

use super::container::{ContainerDelta, ContainerWidget, patch_existing};
use crate::dom::{AlignItems, Element, JustifyContent, LayoutStyle, Length, VisualStyle};
use crate::geom::{Color, Edges, Size};
use crate::widget::ctx::Ctx;

/// 居中容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Center {
    id: crate::dom::WidgetId,
    /// 根节点。
    pub root: Element,
}

super::util::impl_widget_handle!(Center);

impl Center {
    /// 在父节点下建一个居中容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let mut layout = LayoutStyle::default();
        layout.direction = crate::dom::FlexDirection::Column;
        layout.align_items = AlignItems::Center;
        layout.justify_content = JustifyContent::Center;
        let handle = ContainerWidget::new(layout, VisualStyle::default()).mount(cx, parent);
        let root = handle.root;
        Self { id: handle.id, root }
    }

    fn apply(self, cx: &mut Ctx<'_>, delta: ContainerDelta) -> Self {
        patch_existing(cx, self.root, &delta);
        self
    }

    /// 子项间隙。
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
