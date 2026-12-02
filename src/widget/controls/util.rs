//! 控件共享的小工具。

use crate::dom::FontSpec;

/// 给值句柄统一生成 `handle()`。
///
/// 句柄只存 `root`：实例 id 由 `Node.owner` 反查得到，不另存第二份身份。
/// 这样“工具路径句柄”（`Grid::configure`、`InputNumber` 内部输入框）不会伪造 id，
/// `handle()` 永远回答“这个根归谁”。
macro_rules! impl_widget_handle {
    ($handle:ty) => {
        impl $handle {
            /// 控件背后的实例句柄：给任意控件开浮层、按实例卸载或寻址时用。
            #[must_use]
            pub fn handle(&self, cx: &$crate::widget::Ctx<'_>) -> $crate::widget::WidgetHandle {
                cx.handle_of(self.root)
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
