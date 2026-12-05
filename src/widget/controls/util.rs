//! 控件共享的小工具。

use crate::dom::FontSpec;

/// XML attrs 通用类型：`(name, value)` 对列表。
pub type Attrs = [(String, String)];

/// 从 attrs 取一个属性值（精确匹配 name）。
pub fn attr<'a>(attrs: &'a Attrs, name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// parse bool（`true/false`/`on/off`/`1/0`，大小写不敏感）。
pub fn bool_attr(attrs: &Attrs, name: &str, default: bool) -> bool {
    match attr(attrs, name) {
        Some(s) => match s.to_ascii_lowercase().as_str() {
            "true" | "on" | "1" => true,
            "false" | "off" | "0" => false,
            _ => default,
        },
        None => default,
    }
}

/// parse f64（失败 fallback 到 default）。
pub fn f64_attr(attrs: &Attrs, name: &str, default: f64) -> f64 {
    attr(attrs, name).and_then(|v| v.parse::<f64>().ok()).unwrap_or(default)
}

/// parse usize（失败 fallback 到 default）。
pub fn usize_attr(attrs: &Attrs, name: &str, default: usize) -> usize {
    attr(attrs, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(default)
}

/// parse u32（失败 fallback 到 default）。
pub fn u32_attr(attrs: &Attrs, name: &str, default: u32) -> u32 {
    attr(attrs, name).and_then(|v| v.parse::<u32>().ok()).unwrap_or(default)
}

/// 逗号分隔的字符串列表。
///
/// 多属性名合并：`items` / `options` / `tabs` / `steps` / `crumbs` 都支持。
pub fn item_list(attrs: &Attrs) -> Vec<String> {
    for name in ["items", "options", "tabs", "steps", "crumbs"] {
        if let Some(attr) = attr(attrs, name) {
            return attr
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
        }
    }
    Vec::new()
}

/// 给值句柄统一生成 `handle()`。
///
/// 句柄只存 `root`：实例 id 由 `Node.owner` 反查得到，不另存第二份身份。
/// 这样"工具路径句柄"（`Grid::configure`、`InputNumber` 内部输入框）不会伪造 id，
/// `handle()` 永远回答"这个根归谁"。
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
