//! 布局引擎：Taitank 风格的 Flexbox 求解器（DESIGN §7）。
//!
//! 引擎本身是值语义、按帧重建的 `FlexNode` 子树，不持有状态；
//! [`engine`] 模块把它接到新的 `Dom`：只读声明构建子树、求解后把几何与
//! 排版载荷写回实体。文本测量经 [`MeasureProvider`] 注入，这一层不引用 parley。

mod backend;
pub mod dirty;
pub mod engine;
pub mod flex_line;
pub mod flex_node;
mod grid;
pub mod measure;
pub mod style;
pub mod types;

pub use backend::{FlexLayout, LayoutEngine};
pub use engine::{build_node, relayout, to_flex_style};
pub use flex_line::FlexLine;
pub use flex_node::{FlexNode, MAX_FLEX_ITERATIONS};
pub use measure::{FontSpec, MeasureOutput, MeasurePayload, MeasureProvider, MeasureSpec, NoMeasure};
pub use style::FlexStyle;
pub use types::{
    CSSDirection, Dimension, Direction as LayoutDirection, DisplayType, FlexAlign, FlexDirection, FlexWrap, K_AXIS_DIM,
    K_AXIS_END, K_AXIS_START, LayoutAction, LayoutResult, MeasureMode, NodeType as EngineNodeType, PositionType,
    SizeMode, TaitankSize, VALUE_AUTO, VALUE_UNDEFINED, float_is_equal, is_column_direction, is_defined,
    is_reverse_direction, is_row_direction, is_undefined, nan_as_inf,
};
