//! 控件共享的小工具。
//!
//! 同时承载 [`CustomWidget`] / [`WidgetHandle`] trait 与它们的两个辅助类型
//! [`NodeHandle`] / [`CustomAdapter`]——原本在 `markup` 模块，为消除 widget → markup
//! 反向依赖迁到这里。语义上"自定义标签控件句柄"和"内建控件统一句柄"都属于 widget
//! 范畴，合理。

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
    attr(attrs, name)
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(default)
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

// ============================================================================
// CustomWidget / WidgetHandle / NodeHandle / CustomAdapter
// 已迁自 markup 模块，仅在 markup feature 开启时使用。
// ============================================================================

#[cfg(feature = "markup")]
use crate::dom::{Dom, Element};
#[cfg(feature = "markup")]
use crate::geom::Color;
#[cfg(feature = "markup")]
use crate::widget::{Ctx, TableRowData, TextToken};

#[cfg(feature = "markup")]
pub trait CustomWidget: 'static {
    /// 控件根节点。
    fn node(&self) -> Element;

    /// 子元素应该挂到哪个节点（默认根节点）。
    fn content_parent(&self) -> Element {
        self.node()
    }

    /// `text` 绑定。
    fn set_text(&mut self, _cx: &mut Ctx<'_>, _value: &str) {}

    /// 字符串 `value` 绑定。
    fn set_str(&mut self, _cx: &mut Ctx<'_>, _value: &str) {}

    /// 数值 `value` 绑定。
    fn set_number(&mut self, _cx: &mut Ctx<'_>, _value: f64) {}

    /// 布尔绑定（`on` / `checked`）。
    fn set_bool(&mut self, _cx: &mut Ctx<'_>, _value: bool) {}

    /// `disabled` 绑定。
    fn set_enabled(&mut self, _cx: &mut Ctx<'_>, _enabled: bool) {}

    /// `<if test>` 显隐。
    fn set_visible(&mut self, _cx: &mut Ctx<'_>, _visible: bool) {}

    /// 主题切换时的幂等重写（挂载了 `Component` 的控件通常不需要）。
    fn sync(&mut self, _cx: &mut Ctx<'_>) {}
}

#[cfg(feature = "markup")]
pub trait WidgetHandle {
    /// panic / 日志用的控件名。
    fn kind(&self) -> &'static str;

    // ===== 基础绑定方法（和 CustomWidget 签名一致）=====
    fn node(&self) -> Element;
    fn content_parent(&self) -> Element {
        self.node()
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        let _ = (cx, value);
        panic!("<{}> 不支持 text 绑定", self.kind());
    }
    fn set_str(&mut self, cx: &mut Ctx<'_>, value: &str) {
        let _ = (cx, value);
        panic!("<{}> 不支持字符串 value 绑定", self.kind());
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        let _ = (cx, value);
        panic!("<{}> 不支持数值 value 绑定", self.kind());
    }
    fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        let _ = (cx, value);
        panic!("<{}> 不支持 on/checked/open 绑定", self.kind());
    }
    fn set_enabled(&mut self, cx: &mut Ctx<'_>, enabled: bool) {
        let _ = (cx, enabled);
        panic!("<{}> 不支持 disabled 绑定", self.kind());
    }
    fn set_visible(&mut self, cx: &mut Ctx<'_>, visible: bool) {
        let _ = (cx, visible);
        // 默认啥也不做：大多数内建控件的显隐由 Control.write_display 统一处理。
        // Custom 控件自己处理。
    }
    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let _ = cx;
    }

    // ===== WidgetHandle 独有方法，默认返回 None/false/panic =====

    /// 文字色（TextToken）。只有 Text 控件支持。
    fn set_color(&mut self, cx: &mut Ctx<'_>, token: TextToken) {
        let _ = (cx, token);
        panic!("<{}> 不支持 color 绑定", self.kind());
    }

    /// 原始颜色值。只有 Text 控件支持。
    fn set_color_value(&mut self, cx: &mut Ctx<'_>, color: Color) {
        let _ = (cx, color);
        panic!("<{}> 不支持 color_value 绑定", self.kind());
    }

    /// 按钮激活态（工具栏开关按钮用）。
    fn set_active(&mut self, cx: &mut Ctx<'_>, active: bool) {
        let _ = (cx, active);
        panic!("<{}> 不支持激活态", self.kind());
    }

    /// Table 行数据绑定。
    fn set_rows(&mut self, cx: &mut Ctx<'_>, rows: Vec<TableRowData>) {
        let _ = (cx, rows);
        panic!("<{}> 不支持 rows 绑定", self.kind());
    }

    fn is_text_input(&self, key: Element) -> bool {
        let _ = key;
        false
    }
    fn step_from_click(&self, cx: &mut Ctx<'_>, key: Element) -> Option<String> {
        let _ = (cx, key);
        None
    }
    fn is_expanded(&self, store: &Dom) -> Option<bool> {
        let _ = store;
        None
    }
    fn index_of(&self, node: Element) -> Option<usize> {
        let _ = node;
        None
    }
    fn selected_index(&self) -> Option<usize> {
        None
    }
    fn mark_root(&self, index: usize) -> Option<Element> {
        let _ = index;
        None
    }
    fn row_node(&self, index: usize) -> Option<Element> {
        let _ = index;
        None
    }
    fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        let _ = (cx, index);
        panic!("<{}> 不支持选择", self.kind());
    }
}

#[cfg(feature = "markup")]
pub(crate) struct NodeHandle(pub Element);

#[cfg(feature = "markup")]
impl WidgetHandle for NodeHandle {
    fn kind(&self) -> &'static str {
        "结构节点"
    }
    fn node(&self) -> Element {
        self.0
    }
    fn content_parent(&self) -> Element {
        self.0
    }
}

#[cfg(feature = "markup")]
pub(crate) struct CustomAdapter(pub Box<dyn CustomWidget>);

#[cfg(feature = "markup")]
impl WidgetHandle for CustomAdapter {
    fn kind(&self) -> &'static str {
        "<自定义>"
    }
    fn node(&self) -> Element {
        self.0.node()
    }
    fn content_parent(&self) -> Element {
        self.0.content_parent()
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, v: &str) {
        self.0.set_text(cx, v);
    }
    fn set_str(&mut self, cx: &mut Ctx<'_>, v: &str) {
        self.0.set_str(cx, v);
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, v: f64) {
        self.0.set_number(cx, v);
    }
    fn set_bool(&mut self, cx: &mut Ctx<'_>, v: bool) {
        self.0.set_bool(cx, v);
    }
    fn set_enabled(&mut self, cx: &mut Ctx<'_>, v: bool) {
        self.0.set_enabled(cx, v);
    }
    fn set_visible(&mut self, cx: &mut Ctx<'_>, v: bool) {
        self.0.set_visible(cx, v);
    }
    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.0.sync(cx);
    }
}
