//! `scroll` 控件：把任意子树放进一个 `ScrollView` 节点。

use crate::dom::{
    Element, LayoutStyle, Length, NodeData, PrimitiveState, RawCommand, ScrollAxis, ScrollbarDecl, ScrollbarVisibility,
    VisualStyle,
};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, MiscToken};

/// 通用滚动容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Scroll {
    id: crate::dom::WidgetId,
    /// 根节点（就是 `ScrollView`，内容作为它的子节点）。
    pub root: Element,
}

super::util::impl_widget_handle!(Scroll);

pub(crate) struct ScrollWidget {
    root: Element,
    width: Option<f64>,
    height: Option<f64>,
}

impl Scroll {
    /// 在父节点下建一个滚动容器。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, width: f64, height: f64) -> Self {
        let handle = cx.mount_control(parent, ScrollWidget::new(Some(width), Some(height)));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 尺寸交给外部样式（markup 的 `width` / `height` / `grow`）。
    #[cfg(feature = "markup")]
    pub(crate) fn build_auto(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let handle = cx.mount_control(parent, ScrollWidget::new(None, None));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 当前滚动偏移（`ScrollState` 是唯一真相）。
    #[must_use]
    pub fn offset(&self, cx: &Ctx<'_>) -> f64 {
        let Some(node) = cx.node(self.root) else {
            return 0.0;
        };
        match &node.state().primitive {
            PrimitiveState::ScrollView(scroll) => scroll.offset,
            _ => 0.0,
        }
    }
}

impl ScrollWidget {
    fn new(width: Option<f64>, height: Option<f64>) -> Self {
        Self {
            root: Element::default(),
            width,
            height,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = self.width.map_or(Length::Auto, Length::px);
        layout.height = self.height.map_or(Length::Auto, Length::px);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.edit_layout(self.root, |slot| {
            if self.width.is_some() {
                slot.width = layout.width;
            }
            if self.height.is_some() {
                slot.height = layout.height;
            }
        });
        cx.edit_visual(self.root, |slot| slot.background = visual.background);
    }
}

impl Widget for ScrollWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Scroll {
            axis: ScrollAxis::Vertical,
            scrollbar: ScrollbarDecl {
                width: 8.0,
                track_color: Some(theme.misc(MiscToken::ScrollTrack)),
                thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
                visibility: ScrollbarVisibility::Auto,
            },
        });
        self.root = root;
        self.apply(cx);
        root
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        matches!(command, RawCommand::Scroll { target, .. } if *target == cx.widget_id())
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }
}
