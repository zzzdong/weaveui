//! 布局与文本之间的测量桥（DESIGN §7.4）。
//!
//! 布局引擎**永不引用** `parley` / `text`：叶子尺寸一律经 [`MeasureProvider`] 查询。
//! 两个收益：
//!
//! 1. 引擎可用 [`NoMeasure`] 独立单测，不需要字体环境；
//! 2. `layout` 模块不被文本栈拖进依赖图（DESIGN §4 的依赖纪律）。

use std::any::Any;
use std::sync::Arc;

use crate::geom::Size;

// 字体参数属于声明面（`Decl::Text`），这里只再导出。
pub use crate::dom::FontSpec;

/// 一次测量请求。
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureSpec {
    /// 节点 id 的位表示——**只用于 provider 侧缓存 key**，引擎不解释它。
    pub id: u64,
    /// 待测量的文本内容。
    pub content: Arc<str>,
    /// 字体参数。
    pub font: FontSpec,
    /// 是否允许换行（`false` 时按单行测量）。
    pub wrap: bool,
    /// 调用方显式指定的最大宽（`None` = 无限制）。
    pub max_width: Option<f64>,
}

impl MeasureSpec {
    /// 用内容与字体参数构造（默认允许换行）。
    ///
    /// 这里**没有颜色**：颜色不是几何输入，可见色由 `scene` 在绘制边界注入排版结果
    /// 。
    #[must_use]
    pub fn text(id: u64, content: impl Into<Arc<str>>, font: FontSpec) -> Self {
        Self {
            id,
            content: content.into(),
            font,
            wrap: true,
            max_width: None,
        }
    }
}

/// 测量结果。
#[derive(Debug, Clone)]
pub struct MeasureOutput {
    /// 测量得到的尺寸。
    pub size: Size,
    /// 实际使用的换行宽度；绘制**必须**复用它（§7.4 的绘制一致性契约）。
    pub wrap_width: Option<f64>,
    /// 排版结果的不透明载荷（真实类型 `Arc<crate::text::TextLayout>`）。
    pub payload: Option<MeasurePayload>,
}

impl MeasureOutput {
    /// 只给尺寸（非文本叶子 / 无排版结果的场合）。
    #[must_use]
    pub fn sized(size: Size) -> Self {
        Self {
            size,
            wrap_width: None,
            payload: None,
        }
    }
}

/// 排版结果的不透明载荷，与 `core::TextShape` 同构。
pub type MeasurePayload = Arc<dyn Any + Send + Sync>;

/// 叶子测量接口：由 `weaveui::text` 实现，布局引擎只调用。
pub trait MeasureProvider {
    /// 按 `max_width` 约束测量文本。
    ///
    /// `max_width` 是**本次调用的约束**（可能来自 flex 的可用空间），
    /// 与 `spec.max_width`（调用方样式里显式设置的值）不是一回事。
    fn measure_text(&self, spec: &MeasureSpec, max_width: Option<f64>) -> MeasureOutput;

    /// 非文本叶子（图片 / 自定义）的固有尺寸。
    fn intrinsic_size(&self, id: u64) -> Option<Size> {
        let _ = id;
        None
    }
}

/// 不做任何测量的 provider：文本一律零尺寸。
///
/// 用于不涉及文本的布局单测，也是 `layout` 模块对外的默认实现。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMeasure;

impl MeasureProvider for NoMeasure {
    fn measure_text(&self, _spec: &MeasureSpec, _max_width: Option<f64>) -> MeasureOutput {
        MeasureOutput::sized(Size::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_defaults_are_renderable() {
        let f = FontSpec::default();
        assert_eq!(f.size, 16.0);
        assert_eq!(f.weight, 400);
        assert!(f.family.is_none());
    }

    #[test]
    fn measure_spec_allows_wrapping_by_default() {
        let spec = MeasureSpec::text(7, "hello", FontSpec::default());
        assert!(spec.wrap);
        assert_eq!(spec.id, 7);
        assert_eq!(&*spec.content, "hello");
        assert_eq!(spec.max_width, None);
    }

    #[test]
    fn no_measure_reports_zero_size() {
        let spec = MeasureSpec::text(0, "x", FontSpec::default());
        let out = NoMeasure.measure_text(&spec, Some(100.0));
        assert_eq!(out.size, Size::ZERO);
        assert!(out.wrap_width.is_none());
        assert!(out.payload.is_none());
        assert!(NoMeasure.intrinsic_size(0).is_none());
    }
}
