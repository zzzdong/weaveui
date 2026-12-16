//! Flex 样式属性
//!
//! 参考 Taitank::TaitankStyle。物理四边一律用 [`geom::Edges`] 具名访问：
//! 逻辑 Start/End 槽位已删（从未有写入方），RTL 语义由 `axis_start` 的
//! 方向映射承担（RowReverse 的起点是物理右边）。

use crate::dom::{GridItem, GridTracks};
use crate::geom::{Edges, Size};

use super::types::*;

/// Flex 样式
#[derive(Debug, Clone)]
pub struct FlexStyle {
    pub node_type: NodeType,
    pub direction: Direction,
    pub flex_direction: FlexDirection,
    pub justify_content: FlexAlign,
    pub align_content: FlexAlign,
    pub align_items: FlexAlign,
    pub align_self: FlexAlign,
    pub flex_wrap: FlexWrap,
    pub position_type: PositionType,
    pub display_type: DisplayType,
    /// 标记为可滚动容器：自身按视口尺寸布局，子节点在内容画布上自然排布，
    /// 由布局/渲染/命中测试层统一处理滚动偏移与裁剪。
    pub overflow_scroll: bool,
    pub flex_basis: f64,
    pub flex_grow: f64,
    pub flex_shrink: f64,

    /// 外边距（物理四边；默认全零）。
    pub margin: Edges,
    /// 内边距（物理四边；默认全零）。
    pub padding: Edges,
    /// 边框（物理四边；默认全零）。
    pub border: Edges,
    /// 绝对定位 inset（与 `dom::LayoutStyle::inset` 同名同义）；
    /// 未指定的一侧为 `VALUE_UNDEFINED`。
    pub inset: Edges,

    pub dim: [f64; 2],
    pub min_dim: [f64; 2],
    pub max_dim: [f64; 2],

    /// item 之间的间距（主轴方向）
    pub item_space: f64,
    /// Grid 列 / 行间距（`item_space` 仍是 Flex 的主轴间距）。
    pub grid_gap: Size,
    /// Grid 列轨道。
    pub grid_columns: GridTracks,
    /// 作为 Grid 子项时的跨度。
    pub grid_item: GridItem,
}

/// 四边相等比较：NaN（未定义）与 NaN 视为相等，数值带容差。
fn edges_is_equal(a: &Edges, b: &Edges) -> bool {
    float_is_equal(a.top, b.top)
        && float_is_equal(a.right, b.right)
        && float_is_equal(a.bottom, b.bottom)
        && float_is_equal(a.left, b.left)
}

fn dims_are_equal(a: &[f64; 2], b: &[f64; 2]) -> bool {
    float_is_equal(a[0], b[0]) && float_is_equal(a[1], b[1])
}

impl PartialEq for FlexStyle {
    fn eq(&self, other: &Self) -> bool {
        self.node_type == other.node_type
            && self.direction == other.direction
            && self.flex_direction == other.flex_direction
            && self.justify_content == other.justify_content
            && self.align_content == other.align_content
            && self.align_items == other.align_items
            && self.align_self == other.align_self
            && self.flex_wrap == other.flex_wrap
            && self.position_type == other.position_type
            && self.display_type == other.display_type
            && self.overflow_scroll == other.overflow_scroll
            && float_is_equal(self.flex_basis, other.flex_basis)
            && float_is_equal(self.flex_grow, other.flex_grow)
            && float_is_equal(self.flex_shrink, other.flex_shrink)
            && edges_is_equal(&self.margin, &other.margin)
            && edges_is_equal(&self.padding, &other.padding)
            && edges_is_equal(&self.border, &other.border)
            && edges_is_equal(&self.inset, &other.inset)
            && dims_are_equal(&self.dim, &other.dim)
            && dims_are_equal(&self.min_dim, &other.min_dim)
            && dims_are_equal(&self.max_dim, &other.max_dim)
            && float_is_equal(self.item_space, other.item_space)
            && float_is_equal(self.grid_gap.width, other.grid_gap.width)
            && float_is_equal(self.grid_gap.height, other.grid_gap.height)
            && self.grid_columns == other.grid_columns
            && self.grid_item == other.grid_item
    }
}

impl Eq for FlexStyle {}

impl Default for FlexStyle {
    fn default() -> Self {
        Self {
            node_type: NodeType::Default,
            direction: Direction::Inherit,
            flex_direction: FlexDirection::Column, // Taitank 默认 Column
            align_self: FlexAlign::Auto,
            align_items: FlexAlign::Stretch,
            align_content: FlexAlign::Start,
            justify_content: FlexAlign::Start,
            position_type: PositionType::Relative,
            display_type: DisplayType::Flex,
            overflow_scroll: false,

            dim: [VALUE_UNDEFINED; 2],
            min_dim: [VALUE_UNDEFINED; 2],
            max_dim: [VALUE_UNDEFINED; 2],

            inset: Edges::new(VALUE_UNDEFINED, VALUE_UNDEFINED, VALUE_UNDEFINED, VALUE_UNDEFINED),
            margin: Edges::ZERO,
            padding: Edges::ZERO,
            border: Edges::ZERO,

            flex_wrap: FlexWrap::NoWrap,
            flex_grow: 0.0,
            flex_shrink: 1.0, // CSS 标准默认 1；Taitank 原默认 0 会导致 Row 溢出
            flex_basis: VALUE_AUTO,
            item_space: 0.0,
            grid_gap: Size::ZERO,
            grid_columns: GridTracks::default(),
            grid_item: GridItem::default(),
        }
    }
}

impl FlexStyle {
    /// 创建列方向样式（与 Taitank 默认一致）
    pub fn column() -> Self {
        Self {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        }
    }

    /// 创建行方向样式
    pub fn row() -> Self {
        Self {
            flex_direction: FlexDirection::Row,
            ..Default::default()
        }
    }

    // ---- Dimension ----

    pub fn set_dimension_axis(&mut self, axis: FlexDirection, value: f64) {
        self.dim[K_AXIS_DIM[axis as usize] as usize] = value;
    }

    pub fn get_dimension_axis(&self, axis: FlexDirection) -> f64 {
        self.dim[K_AXIS_DIM[axis as usize] as usize]
    }

    pub fn is_dimension_auto(&self, axis: FlexDirection) -> bool {
        is_undefined(self.dim[K_AXIS_DIM[axis as usize] as usize])
    }

    // ---- Margin ----

    /// 主轴起点侧外边距（Row→左，RowReverse→右，Column→上，ColumnReverse→下）。
    pub fn get_start_margin(&self, axis: FlexDirection) -> f64 {
        let v = self.margin.get(axis_start(axis));
        if is_defined(v) { v } else { 0.0 }
    }

    pub fn get_end_margin(&self, axis: FlexDirection) -> f64 {
        let v = self.margin.get(axis_end(axis));
        if is_defined(v) { v } else { 0.0 }
    }

    pub fn is_auto_start_margin(&self, axis: FlexDirection) -> bool {
        is_undefined(self.margin.get(axis_start(axis)))
    }

    pub fn is_auto_end_margin(&self, axis: FlexDirection) -> bool {
        is_undefined(self.margin.get(axis_end(axis)))
    }

    pub fn is_auto_margin(&self, axis: FlexDirection) -> bool {
        self.is_auto_start_margin(axis) || self.is_auto_end_margin(axis)
    }

    // ---- Border ----

    pub fn get_start_border(&self, axis: FlexDirection) -> f64 {
        let v = self.border.get(axis_start(axis));
        if is_defined(v) { v } else { 0.0 }
    }

    pub fn get_end_border(&self, axis: FlexDirection) -> f64 {
        let v = self.border.get(axis_end(axis));
        if is_defined(v) { v } else { 0.0 }
    }

    // ---- Padding ----

    pub fn get_start_padding(&self, axis: FlexDirection) -> f64 {
        let v = self.padding.get(axis_start(axis));
        if is_defined(v) { v } else { 0.0 }
    }

    pub fn get_end_padding(&self, axis: FlexDirection) -> f64 {
        let v = self.padding.get(axis_end(axis));
        if is_defined(v) { v } else { 0.0 }
    }

    // ---- Inset ----

    /// 主轴起点侧 inset（绝对定位的原点偏移）；未指定返回 `VALUE_AUTO`。
    pub fn get_start_position(&self, axis: FlexDirection) -> f64 {
        let v = self.inset.get(axis_start(axis));
        if is_defined(v) { v } else { VALUE_AUTO }
    }

    pub fn get_end_position(&self, axis: FlexDirection) -> f64 {
        let v = self.inset.get(axis_end(axis));
        if is_defined(v) { v } else { VALUE_AUTO }
    }

    // ---- Flex Basis ----

    pub fn get_flex_basis(&self) -> f64 {
        if is_defined(self.flex_basis) {
            self.flex_basis
        } else {
            VALUE_AUTO
        }
    }
}
