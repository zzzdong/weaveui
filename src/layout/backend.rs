//! 布局后端接口与真实实现：由 `runtime` 注入，接口归 `layout` 层所有。

use crate::dom::{Dom, Element};
use crate::geom::{Rect, Size};

use super::engine;
use super::measure::MeasureProvider;

/// 布局后端：重排指定实体，返回需要重画的逻辑矩形（旧 ∪ 新）。
pub trait LayoutEngine {
    /// 重排指定实体。
    fn relayout(&mut self, store: &mut Dom, ids: &[Element]) -> Vec<Rect>;
}

/// Taitank 风格 flex 引擎。
///
/// 文本测量经 [`MeasureProvider`] 从组合根注入：`layout` 自己不认识文本引擎，
/// 也不传递任何 parley / `visual` 类型。`&dyn` 让上层可以复用同一个测量器
/// （布局与插入符定位共用一份缓存）。
pub struct FlexLayout {
    viewport: Size,
    measures: Box<dyn MeasureProvider>,
}

impl FlexLayout {
    /// 按逻辑视口尺寸与注入的测量器创建。
    #[must_use]
    pub fn new(width: f64, height: f64, measures: Box<dyn MeasureProvider>) -> Self {
        Self {
            viewport: Size::new(width, height),
            measures,
        }
    }
}

impl LayoutEngine for FlexLayout {
    fn relayout(&mut self, store: &mut Dom, ids: &[Element]) -> Vec<Rect> {
        engine::relayout(store, ids, self.viewport, self.measures.as_ref())
    }
}
