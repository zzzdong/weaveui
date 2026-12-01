//! 容器控件的共享实现：布局 / 视觉状态在实例里，链式 setter 走增量消息。

use std::any::Any;

use super::ctx::{Ctx, StyleMsg, Widget};
use crate::dom::{
    AlignItems, Element, GridTracks, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle, WidgetId,
};
use crate::geom::{Color, Edges, Size};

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

pub(crate) enum ContainerMsg {
    Apply(ContainerDelta),
}

pub(crate) struct ContainerWidget {
    pub(crate) root: Element,
    pub(crate) layout: LayoutStyle,
    pub(crate) visual: VisualStyle,
}

impl ContainerWidget {
    pub(crate) fn new(layout: LayoutStyle, visual: VisualStyle) -> Self {
        Self {
            root: Element::default(),
            layout,
            visual,
        }
    }

    pub(crate) fn mount(self, cx: &mut Ctx<'_>, parent: Element) -> (WidgetId, Element) {
        let handle = cx.mount_control(parent, self);
        (handle.id, handle.root)
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        cx.set_layout(self.root, self.layout);
        cx.set_visual(self.root, self.visual.clone());
    }

    fn patch(&mut self, delta: ContainerDelta) {
        if let Some(gap) = delta.gap {
            self.layout.gap = gap;
        }
        if let Some(padding) = delta.padding {
            self.layout.padding = padding;
        }
        if let Some(width) = delta.width {
            self.layout.width = width;
        }
        if let Some(height) = delta.height {
            self.layout.height = height;
        }
        if let Some(align) = delta.align_items {
            self.layout.align_items = align;
        }
        if let Some(justify) = delta.justify_content {
            self.layout.justify_content = justify;
        }
        if let Some(grow) = delta.flex_grow {
            self.layout.flex_grow = grow;
        }
        if let Some(border) = delta.border {
            self.layout.border = border;
        }
        if let Some(color) = delta.border_color {
            self.visual.border_color = color;
        }
        if let Some(color) = delta.color {
            self.visual.color = color;
        }
        if let Some(cursor) = delta.cursor {
            self.visual.cursor = cursor;
        }
        if let Some(background) = delta.background {
            self.visual.background = background;
        }
        if let Some(columns) = delta.grid_columns {
            self.layout.display = crate::dom::Display::Grid;
            self.layout.grid_columns = columns;
        }
    }
}

impl Widget for ContainerWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.root = root;
        self.apply(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(ContainerMsg::Apply(delta)) = msg.downcast_ref::<ContainerMsg>() else {
            return false;
        };
        self.patch(delta.clone());
        self.apply(cx);
        true
    }
}

/// 把增量应用到“未实例化”的既有节点（`Grid::configure` 工具路径）。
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
    cx.set_layout_external(root, layout);
    cx.set_visual_external(root, visual);
}
