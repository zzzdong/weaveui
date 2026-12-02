//! `space` 控件：可配置方向的间隔容器。

use super::container::{ContainerDelta, ContainerMsg, ContainerWidget};
use crate::dom::{AlignItems, Element, FlexDirection, JustifyContent, LayoutStyle, VisualStyle, WidgetId};
use crate::geom::Size;
use crate::widget::ctx::Ctx;

/// 间隔容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Space {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

impl Space {
    /// 在父节点下建一个容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, direction: FlexDirection, gap: f64) -> Self {
        let mut layout = LayoutStyle::default();
        layout.direction = direction;
        layout.gap = Size::new(gap, gap);
        let (id, root) = ContainerWidget::new(layout, VisualStyle::default()).mount(cx, parent);
        Self { id, root }
    }

    fn apply(self, cx: &mut Ctx<'_>, delta: ContainerDelta) -> Self {
        cx.tell(self.id, ContainerMsg::Apply(delta));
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
