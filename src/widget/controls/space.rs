//! `space` 控件：可配置方向的间隔容器。

use super::container::{ContainerDelta, ContainerWidget, patch_existing};
use crate::dom::{AlignItems, Element, FlexDirection, JustifyContent, LayoutStyle, VisualStyle};
use crate::geom::Size;
use crate::widget::ctx::Ctx;

/// 间隔容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Space {
    id: crate::dom::WidgetId,
    /// 根节点。
    pub root: Element,
}

super::util::impl_widget_handle!(Space);

impl Space {
    /// 在父节点下建一个容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, direction: FlexDirection, gap: f64) -> Self {
        let mut layout = LayoutStyle::default();
        layout.direction = direction;
        layout.gap = Size::new(gap, gap);
        let handle = ContainerWidget::new(layout, VisualStyle::default()).mount(cx, parent);
        let root = handle.root;
        Self { id: handle.id, root }
    }

    fn apply(self, cx: &mut Ctx<'_>, delta: ContainerDelta) -> Self {
        patch_existing(cx, self.root, &delta);
        self
    }

    /// 交叉轴对齐。
    pub fn with_align(self, cx: &mut Ctx<'_>, align: AlignItems) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                align_items: Some(align),
                ..ContainerDelta::default()
            },
        )
    }

    /// 主轴分配。
    pub fn with_justify(self, cx: &mut Ctx<'_>, justify: JustifyContent) -> Self {
        self.apply(
            cx,
            ContainerDelta {
                justify_content: Some(justify),
                ..ContainerDelta::default()
            },
        )
    }
}
