//! 布局引擎基础类型定义
//!
//! 参考 Taitank (Tencent) / W3C CSS Flexbox 规范

use crate::geom::{Edge, Edges};

/// 布局方向（LTR / RTL）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Inherit,
    Ltr,
    Rtl,
}

/// Flex 方向：主轴方向
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

/// Flex 换行模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexWrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

/// Flex 对齐方式（用于 justify-content, align-items, align-self, align-content）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexAlign {
    Auto,
    Start,
    Center,
    End,
    Stretch,
    Baseline,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// 维度（宽/高）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Width = 0,
    Height = 1,
}

/// 定位类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionType {
    Relative,
    Absolute,
}

/// 显示类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayType {
    Flex,
    /// 简易 Grid（表单型二维对齐）。
    Grid,
    None,
}

/// 节点类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeType {
    Default,
    Text,
}

/// 测量模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureMode {
    Undefined,
    Exactly,
    AtMost,
}

/// 布局动作（用于缓存和分阶段测量）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutAction {
    MeasureWidth = 1,
    MeasureHeight = 2,
    Layout = 3,
}

/// 尺寸
#[derive(Debug, Clone, Copy)]
pub struct TaitankSize {
    pub width: f64,
    pub height: f64,
}

/// 尺寸 + 测量模式
#[derive(Debug, Clone, Copy)]
pub struct SizeMode {
    pub width_measure_mode: MeasureMode,
    pub height_measure_mode: MeasureMode,
}

/// 布局计算结果（参考 Taitank::TaitankLayout）
#[derive(Debug, Clone)]
pub struct LayoutResult {
    /// 求解后的边位置：`left` / `top` 即 `get_left` / `get_top` 的来源。
    pub position: Edges,
    /// 求解后的外边距（`resolve_style_values` 按主轴 / 交叉轴槽位写入）。
    pub margin: Edges,
    /// 求解后的内边距。
    pub padding: Edges,
    /// 求解后的边框。
    pub border: Edges,
    /// 尺寸 [width, height]
    pub dim: [f64; 2],
    pub had_overflow: bool,
    pub direction: Direction,

    /// 弹性基础尺寸
    pub flex_base_size: f64,
    /// 假设主轴外边距框尺寸
    pub hypothetical_main_axis_margin_boxsize: f64,
    /// 假设主轴尺寸
    pub hypothetical_main_axis_size: f64,
}

impl Default for LayoutResult {
    fn default() -> Self {
        Self {
            position: Edges::ZERO,
            dim: [0.0; 2],
            margin: Edges::ZERO,
            padding: Edges::ZERO,
            border: Edges::ZERO,
            had_overflow: false,
            direction: Direction::Inherit,
            flex_base_size: 0.0,
            hypothetical_main_axis_margin_boxsize: 0.0,
            hypothetical_main_axis_size: 0.0,
        }
    }
}

/// Flex 主轴的起点物理边（Row→左，RowReverse→右，Column→上，ColumnReverse→下）。
///
/// 逻辑 Start/End 槽位已删：从未有写入方，RTL 语义由方向映射承担
/// （RowReverse 的起点是物理右边，ColumnReverse 的起点是物理下边）。
#[must_use]
pub fn axis_start(axis: FlexDirection) -> Edge {
    match axis {
        FlexDirection::Row => Edge::Left,
        FlexDirection::RowReverse => Edge::Right,
        FlexDirection::Column => Edge::Top,
        FlexDirection::ColumnReverse => Edge::Bottom,
    }
}

/// Flex 主轴的终点物理边。
#[must_use]
pub fn axis_end(axis: FlexDirection) -> Edge {
    match axis {
        FlexDirection::Row => Edge::Right,
        FlexDirection::RowReverse => Edge::Left,
        FlexDirection::Column => Edge::Bottom,
        FlexDirection::ColumnReverse => Edge::Top,
    }
}

pub const K_AXIS_DIM: [Dimension; 4] = [Dimension::Width, Dimension::Width, Dimension::Height, Dimension::Height];

/// 判断是否为 Row 方向
pub fn is_row_direction(dir: FlexDirection) -> bool {
    matches!(dir, FlexDirection::Row | FlexDirection::RowReverse)
}

/// 判断是否为 Column 方向
pub fn is_column_direction(dir: FlexDirection) -> bool {
    matches!(dir, FlexDirection::Column | FlexDirection::ColumnReverse)
}

/// 判断是否为 Reverse 方向
pub fn is_reverse_direction(dir: FlexDirection) -> bool {
    matches!(dir, FlexDirection::RowReverse | FlexDirection::ColumnReverse)
}

/// NaN 作为"未定义"的值
pub const VALUE_UNDEFINED: f64 = f64::NAN;

/// ⚠️ **`VALUE_AUTO` 与 `VALUE_UNDEFINED` 是同一个值（都是 NaN）** —— 语义不同但**无法区分**。
///
/// 样式层的 [`crate::dom::Length`]（Px/Auto）在映射到布局引擎时经 `resolve()` 折叠成
/// 裸 `f64`；引擎内部（`FlexStyle` / `LayoutResult`）不携带单位标记，Auto 即 NaN。
///
/// **因此两条硬规则**（由 `sentinels_are_distinguishable_only_by_is_nan` 钉住）：
/// 1. 判定必须一律用 [`is_undefined`] / [`is_defined`]（即 `v.is_nan()`）；
/// 2. **永远不要写 `v == VALUE_AUTO` 之类** —— `NaN != NaN` 恒为 `false`，
///    这样的代码**编译通过、测试也可能通过，但语义是错的**。
pub const VALUE_AUTO: f64 = f64::NAN;

/// 判断值是否已定义（非 NaN）
pub fn is_defined(v: f64) -> bool {
    !v.is_nan()
}

/// 判断值是否未定义
pub fn is_undefined(v: f64) -> bool {
    v.is_nan()
}

/// NaN 转 INF
pub fn nan_as_inf(n: f64) -> f64 {
    if n.is_nan() { f64::INFINITY } else { n }
}

/// 浮点数近似相等比较
pub fn float_is_equal(a: f64, b: f64) -> bool {
    if is_undefined(a) {
        return is_undefined(b);
    }
    if is_undefined(b) {
        return is_undefined(a);
    }
    (a - b).abs() < 0.0001
}
