//! 布局与文本的桥：在组合根把唯一的 `TextEngine` 适配成 `MeasureProvider`。
//!
//! 这层适配必须放在 `runtime`：`layout` 不能认识 parley，`text` 也不该反向依赖
//! 布局的 trait。放在这里后，Flex 求解与插入符定位共用同一份测量缓存，
//! 不会出现“同一个前缀两套排版口径”。

use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

use crate::layout::{MeasureOutput, MeasureProvider, MeasureSpec};
use crate::text::TextEngine;

/// 共享文本引擎的布局测量适配器。
pub(crate) struct TextMeasures(pub(crate) Rc<TextEngine>);

impl MeasureProvider for TextMeasures {
    fn measure_text(&self, spec: &MeasureSpec, max_width: Option<f64>) -> MeasureOutput {
        // 引擎当次约束优先；没有约束时退回调用方样式里的显式上限。
        let width = max_width.or(spec.max_width);
        let result = self.0.measure(&spec.content, &spec.font, width);
        MeasureOutput {
            size: result.size,
            wrap_width: result.wrap_width,
            payload: Some(result.layout as Arc<dyn Any + Send + Sync>),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::FontSpec;

    #[test]
    fn adapter_carries_the_layout_payload_through() {
        let measures = TextMeasures(Rc::new(TextEngine::new()));
        let spec = MeasureSpec::text(1, "hello", FontSpec::default());
        let output = measures.measure_text(&spec, Some(100.0));
        assert!(output.size.width > 0.0);
        assert!(output.size.height > 0.0);
        assert_eq!(output.wrap_width, Some(100.0));
        assert!(output.payload.is_some(), "排版载荷必须随测量结果回流");
    }
}
