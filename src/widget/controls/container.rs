//! 容器控件的共享实现：构造期写一次布局 / 视觉，链式 setter 直接读写节点。
//!
//! 容器没有自己的持久状态：布局与视觉都在 DOM 上，setter 用
//! [`patch_existing`] 做读-改-写；实例只在主题切换时重算背景 token。

use crate::dom::{AlignItems, Element, GridTracks, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle};
use crate::geom::{Color, Edges, Size};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::BgToken;

/// 一次容器属性增量。
#[derive(Debug, Default, Clone)]
pub(crate) struct ContainerDelta {
    pub(crate) gap: Option<Size>,
    pub(crate) padding: Option<Edges>,
    pub(crate) width: Option<Length>,
    pub(crate) height: Option<Length>,
    pub(crate) align_items: Option<AlignItems>,
    pub(crate) justify_content: Option<JustifyContent>,
    pub(crate) flex_grow: Option<f64>,
    pub(crate) border: Option<Edges>,
    pub(crate) border_color: Option<Color>,
    pub(crate) color: Option<Color>,
    pub(crate) cursor: Option<crate::dom::Cursor>,
    pub(crate) background: Option<Color>,
    pub(crate) grid_columns: Option<GridTracks>,
}

pub(crate) struct ContainerWidget {
    pub(crate) root: Element,
    layout: LayoutStyle,
    visual: VisualStyle,
    /// 背景取自主题 token：主题切换时按 token 重算。
    theme_bg: Option<BgToken>,
}

impl ContainerWidget {
    pub(crate) fn new(layout: LayoutStyle, visual: VisualStyle) -> Self {
        Self {
            root: Element::default(),
            layout,
            visual,
            theme_bg: None,
        }
    }

    /// 背景跟随主题 token（`Column` / `Grid` 用）。
    pub(crate) fn theme_bg(mut self, token: BgToken) -> Self {
        self.theme_bg = Some(token);
        self
    }

    pub(crate) fn mount(self, cx: &mut Ctx<'_>, parent: Element) -> crate::widget::WidgetHandle {
        cx.mount_control(parent, self)
    }
}

impl Widget for ContainerWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.root = root;
        cx.set_layout(root, self.layout);
        cx.set_visual(root, self.visual.clone());
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let Some(token) = self.theme_bg else {
            return;
        };
        let background = cx.theme().bg(token);
        cx.edit_visual(self.root, |visual| visual.background = background);
    }
}

/// 把增量应用到“未实例化”的既有节点（`Grid::configure` 工具路径）。
///
/// 用户面可见的容器 setter 也走这里：读当前样式 → 打补丁 → 写回，只动 delta 指定的字段。
pub(crate) fn patch_existing(cx: &mut Ctx<'_>, root: Element, delta: &ContainerDelta) {
    let mut layout = cx
        .node(root)
        .map_or_else(LayoutStyle::default, |node| *node.layout_style());
    let mut visual = cx
        .node(root)
        .map_or_else(VisualStyle::default, |node| node.visual().clone());
    if let Some(gap) = delta.gap {
        layout.gap = gap;
    }
    if let Some(padding) = delta.padding {
        layout.padding = padding;
    }
    if let Some(width) = delta.width {
        layout.width = width;
    }
    if let Some(height) = delta.height {
        layout.height = height;
    }
    if let Some(align) = delta.align_items {
        layout.align_items = align;
    }
    if let Some(justify) = delta.justify_content {
        layout.justify_content = justify;
    }
    if let Some(grow) = delta.flex_grow {
        layout.flex_grow = grow;
    }
    if let Some(border) = delta.border {
        layout.border = border;
    }
    if let Some(color) = delta.border_color {
        visual.border_color = color;
    }
    if let Some(color) = delta.color {
        visual.color = color;
    }
    if let Some(cursor) = delta.cursor {
        visual.cursor = cursor;
    }
    if let Some(background) = delta.background {
        visual.background = background;
    }
    if let Some(columns) = delta.grid_columns {
        layout.display = crate::dom::Display::Grid;
        layout.grid_columns = columns;
    }
    cx.set_layout(root, layout);
    cx.set_visual(root, visual);
}
