//! 控件共享的小工具。

use crate::dom::FontSpec;

/// 比例夹到 `0..=1`，非有限值按 0 处理。
pub(super) fn clamp_ratio(value: f64) -> f64 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }
}

pub(super) fn font_spec(style: crate::widget::theme::TextStyle) -> FontSpec {
    FontSpec {
        size: style.size,
        weight: style.weight,
        line_height: Some(style.line_height),
        ..FontSpec::default()
    }
}
