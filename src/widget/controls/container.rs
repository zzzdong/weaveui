//! 容器控件的共享实现：构造期写一次布局 / 视觉，链式 setter 直接读写节点。
//!
//! 容器没有自己的持久状态：布局与视觉都在 DOM 上，setter 用
//! [`patch_existing`] 做读-改-写；实例只在主题切换时重算背景 token。

use crate::dom::{
    AlignItems, Display, Element, FlexDirection, GridTracks, JustifyContent, LayoutStyle, Length, NodeData, VisualStyle,
};
use crate::geom::{Color, Edges, Size};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::BgToken;

/// 容器种类：布局基线与主题背景的**唯一定义**。
///
/// 程序化构造（`Column::build` 等）与 markup 的结构节点（根元素 / `<Div>` / `<if>` /
/// `<for>`）都从这里取默认值。两条物化路径曾经各写一份，结果根 `<Column>` 缺了
/// `align-items: stretch`，与嵌套写法布局不一致——默认值只允许有一个出处。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContainerKind {
    Column,
    Row,
    Grid,
    Center,
    Scroll,
    /// 纯布局容器（`Space`）：没有容器基线，方向与间隙由调用点传入。
    Space,
}

impl ContainerKind {
    /// 布局基线：只含「容器种类」决定的字段；尺寸 / 内边距 / 列轨道由调用点追加。
    pub(crate) fn layout(self) -> LayoutStyle {
        let mut layout = LayoutStyle::default();
        match self {
            // 纵向容器默认 `align-items: stretch`（与 CSS 的 `normal` 一致）：
            // 窗口拉宽时子项跟着填满，否则每个子节点都停在自身内容宽度上。
            Self::Column => {
                layout.direction = FlexDirection::Column;
                layout.align_items = AlignItems::Stretch;
            }
            Self::Row => {
                layout.direction = FlexDirection::Row;
                layout.align_items = AlignItems::Center;
            }
            Self::Grid => {
                layout.display = Display::Grid;
                layout.align_items = AlignItems::Stretch;
            }
            Self::Center => {
                layout.direction = FlexDirection::Column;
                layout.align_items = AlignItems::Center;
                layout.justify_content = JustifyContent::Center;
            }
            Self::Scroll => layout.align_items = AlignItems::Stretch,
            Self::Space => {}
        }
        layout
    }

    /// 背景 token；`None` 表示透明。
    pub(crate) fn background(self) -> Option<BgToken> {
        match self {
            Self::Column | Self::Grid => Some(BgToken::Container),
            Self::Row | Self::Center | Self::Space => None,
            Self::Scroll => Some(BgToken::SpecialComponent),
        }
    }
}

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
    kind: ContainerKind,
    layout: LayoutStyle,
}

impl ContainerWidget {
    /// 按种类基线建容器；调用点用 [`ContainerWidget::with_layout`] 追加尺寸 / 内边距。
    pub(crate) fn new(kind: ContainerKind) -> Self {
        Self {
            root: Element::default(),
            kind,
            layout: kind.layout(),
        }
    }

    pub(crate) fn with_layout(mut self, edit: impl FnOnce(&mut LayoutStyle)) -> Self {
        edit(&mut self.layout);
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
        let mut visual = VisualStyle::default();
        if let Some(token) = self.kind.background() {
            visual.background = cx.theme().bg(token);
        }
        cx.set_visual(root, visual);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let Some(token) = self.kind.background() else {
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
