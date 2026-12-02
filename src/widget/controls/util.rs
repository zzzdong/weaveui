//! 控件共享的小工具。

use crate::dom::FontSpec;

/// 给值句柄统一生成 `handle()`。
///
/// 值句柄额外存一个 `id`（不重复存 `root`）：`id` 供命令寻址、浮层归属与卸载使用，
/// `root` 仍由句柄自己的字段提供。所有控件走同一段实现，避免各写各的 accessor。
macro_rules! impl_widget_handle {
    ($handle:ty) => {
        impl $handle {
            /// 控件背后的实例句柄：给任意控件开浮层、按实例卸载或寻址时用。
            #[must_use]
            pub const fn handle(&self) -> $crate::widget::WidgetHandle {
                $crate::widget::WidgetHandle {
                    id: self.id,
                    root: self.root,
                }
            }
        }
    };
}
pub(crate) use impl_widget_handle;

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
