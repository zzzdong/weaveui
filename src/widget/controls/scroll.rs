//! `scroll` 控件：把任意子树放进一个 `ScrollView` 节点。

use super::container::ContainerKind;
use crate::dom::{
    Element, LayoutStyle, Length, NodeData, PrimitiveState, RawCommand, ScrollAxis, ScrollbarDecl, ScrollbarVisibility,
};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{MiscToken, UiTheme};

/// 滚动容器的节点数据：滚动条声明只在这里定义（markup 的结构节点也用它）。
pub(crate) fn scroll_node(theme: &UiTheme, axis: ScrollAxis) -> NodeData {
    NodeData::Scroll {
        axis,
        scrollbar: ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: ScrollbarVisibility::Auto,
        },
    }
}

/// 通用滚动容器句柄。
#[derive(Debug, Clone, Copy)]
pub struct Scroll {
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
        Self { root: handle.root }
    }

    /// 尺寸交给外部样式（markup 的 `width` / `height` / `grow`）。
    #[cfg(feature = "markup")]
    pub(crate) fn build_auto(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let handle = cx.mount_control(parent, ScrollWidget::new(None, None));
        Self { root: handle.root }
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

    /// 基线布局 + 构造期给定的固定尺寸；`None` 一轴交给外部样式。
    fn layout(&self) -> LayoutStyle {
        let mut layout = ContainerKind::Scroll.layout();
        if let Some(width) = self.width {
            layout.width = Length::px(width);
        }
        if let Some(height) = self.height {
            layout.height = Length::px(height);
        }
        layout
    }

    /// 只重算随主题变化的部分：布局基线与主题无关，构建期写一次就够。
    fn apply_theme(&self, cx: &mut Ctx<'_>) {
        if let Some(token) = ContainerKind::Scroll.background() {
            let background = cx.theme().bg(token);
            cx.edit_visual(self.root, |slot| slot.background = background);
        }
    }
}

impl Widget for ScrollWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(scroll_node(&theme, ScrollAxis::Vertical));
        self.root = root;
        cx.set_layout(root, self.layout());
        self.apply_theme(cx);
        root
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        matches!(command, RawCommand::Scroll { target, .. } if *target == cx.widget_id())
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_theme(cx);
    }
}
