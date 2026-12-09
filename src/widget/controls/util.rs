//! 控件共享的小工具。
//!
//! 同时承载 [`CustomWidget`] / [`WidgetHandle`] trait 与它们的两个辅助类型
//! [`NodeHandle`] / [`CustomAdapter`]——原本在 `markup` 模块，为消除 widget → markup
//! 反向依赖迁到这里。语义上"自定义标签控件句柄"和"内建控件统一句柄"都属于 widget
//! 范畴，合理。

use crate::dom::FontSpec;

// ============================================================================
// XML 属性解析：只有 markup 会构造这些 `(name, value)` 对，控件上的 `from_xml`
// 也只是 XML → 控件构造的适配层，因此整组随 feature 一起编译或消失。
// ============================================================================

/// XML attrs 通用类型：`(name, value)` 对列表。
#[cfg(feature = "markup")]
pub type Attrs = [(String, String)];

/// 从 attrs 取一个属性值（精确匹配 name）。
#[cfg(feature = "markup")]
pub fn attr<'a>(attrs: &'a Attrs, name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// parse bool（`true/false`/`on/off`/`1/0`，大小写不敏感）。
#[cfg(feature = "markup")]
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
#[cfg(feature = "markup")]
pub fn f64_attr(attrs: &Attrs, name: &str, default: f64) -> f64 {
    attr(attrs, name).and_then(|v| v.parse::<f64>().ok()).unwrap_or(default)
}

/// parse usize（失败 fallback 到 default）。
#[cfg(feature = "markup")]
pub fn usize_attr(attrs: &Attrs, name: &str, default: usize) -> usize {
    attr(attrs, name)
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(default)
}

/// parse u32（失败 fallback 到 default）。
#[cfg(feature = "markup")]
pub fn u32_attr(attrs: &Attrs, name: &str, default: u32) -> u32 {
    attr(attrs, name).and_then(|v| v.parse::<u32>().ok()).unwrap_or(default)
}

/// 逗号分隔的字符串列表。
///
/// 多属性名合并：`items` / `options` / `tabs` / `steps` / `crumbs` 都支持。
#[cfg(feature = "markup")]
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
    /// 运行时替换选项集（`Select` / `Tabs`）。
    fn set_items(&mut self, cx: &mut Ctx<'_>, items: &[&str]) {
        let _ = (cx, items);
        panic!("<{}> 不支持运行时选项集", self.kind());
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

#[cfg(all(test, feature = "markup"))]
mod tests {
    use super::*;

    fn attrs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    // ========================================================================
    // attr / bool_attr / f64_attr / usize_attr / u32_attr
    // ========================================================================

    #[test]
    fn attr_finds_exact_name() {
        let a = attrs(&[("color", "red"), ("size", "12")]);
        assert_eq!(attr(&a, "color"), Some("red"));
        assert_eq!(attr(&a, "size"), Some("12"));
    }

    #[test]
    fn attr_returns_none_for_missing() {
        let a = attrs(&[("color", "red")]);
        assert_eq!(attr(&a, "nope"), None);
    }

    #[test]
    fn bool_attr_true_variants() {
        for lit in ["true", "TRUE", "True", "on", "ON", "1"] {
            let a = attrs(&[("checked", lit)]);
            assert!(bool_attr(&a, "checked", false), "字面量 {lit} 应解析为 true");
        }
    }

    #[test]
    fn bool_attr_false_variants() {
        for lit in ["false", "FALSE", "off", "OFF", "0"] {
            let a = attrs(&[("checked", lit)]);
            assert!(!bool_attr(&a, "checked", true), "字面量 {lit} 应解析为 false");
        }
    }

    #[test]
    fn bool_attr_default_when_missing_or_garbage() {
        let missing = attrs(&[]);
        assert!(bool_attr(&missing, "x", true));
        assert!(!bool_attr(&missing, "x", false));
        let garbage = attrs(&[("x", "maybe")]);
        assert!(bool_attr(&garbage, "x", true));
        assert!(!bool_attr(&garbage, "x", false));
    }

    #[test]
    fn f64_attr_parses_and_falls_back() {
        let good = attrs(&[("v", "2.75")]);
        assert!((f64_attr(&good, "v", 0.0) - 2.75_f64).abs() < 1e-9);
        let bad = attrs(&[("v", "abc")]);
        assert_eq!(f64_attr(&bad, "v", 2.5), 2.5);
        let missing = attrs(&[]);
        assert_eq!(f64_attr(&missing, "v", 1.0), 1.0);
    }

    #[test]
    fn usize_attr_parses_and_falls_back() {
        let good = attrs(&[("n", "42")]);
        assert_eq!(usize_attr(&good, "n", 0), 42);
        let negative = attrs(&[("n", "-1")]);
        assert_eq!(usize_attr(&negative, "n", 99), 99);
        let float_lit = attrs(&[("n", "3.14")]);
        assert_eq!(usize_attr(&float_lit, "n", 7), 7);
    }

    #[test]
    fn u32_attr_parses_and_falls_back() {
        let good = attrs(&[("n", "100")]);
        assert_eq!(u32_attr(&good, "n", 0), 100);
        let overflow = attrs(&[("n", "999999999999999999")]);
        assert_eq!(u32_attr(&overflow, "n", 3), 3);
    }

    // ========================================================================
    // item_list — 多属性名合并 + 去空 + trim
    // ========================================================================

    #[test]
    fn item_list_supports_items_alias() {
        let a = attrs(&[("items", "A, B, C")]);
        assert_eq!(item_list(&a), vec!["A", "B", "C"]);
    }

    #[test]
    fn item_list_supports_options_alias() {
        let a = attrs(&[("options", "on, off")]);
        assert_eq!(item_list(&a), vec!["on", "off"]);
    }

    #[test]
    fn item_list_supports_tabs_steps_crumbs() {
        let a = attrs(&[("tabs", "首页,设置")]);
        assert_eq!(item_list(&a), vec!["首页", "设置"]);
        let b = attrs(&[("steps", "one, two, three")]);
        assert_eq!(item_list(&b), vec!["one", "two", "three"]);
        let c = attrs(&[("crumbs", "a,b")]);
        assert_eq!(item_list(&c), vec!["a", "b"]);
    }

    #[test]
    fn item_list_skips_empty_entries() {
        let a = attrs(&[("items", ", A, , B,")]);
        assert_eq!(item_list(&a), vec!["A", "B"]);
    }

    #[test]
    fn item_list_first_alias_wins() {
        // 同时给 items 和 options：items 先试，应该取 items
        let a = attrs(&[("items", "only_items"), ("options", "only_options")]);
        assert_eq!(item_list(&a), vec!["only_items"]);
    }

    #[test]
    fn item_list_returns_empty_when_no_known_attr() {
        let a = attrs(&[("color", "red"), ("size", "big")]);
        assert!(item_list(&a).is_empty());
    }
}

/// `clamp_ratio` 与 markup 无关，单独成模块，保证关掉 markup 时仍被测试。
#[cfg(test)]
mod ratio_tests {
    use super::clamp_ratio;

    #[test]
    fn clamp_ratio_clamps_to_zero_one() {
        assert_eq!(clamp_ratio(-0.5), 0.0);
        assert_eq!(clamp_ratio(1.5), 1.0);
        assert_eq!(clamp_ratio(0.5), 0.5);
    }

    #[test]
    fn clamp_ratio_non_finite_becomes_zero() {
        assert_eq!(clamp_ratio(f64::INFINITY), 0.0);
        assert_eq!(clamp_ratio(f64::NEG_INFINITY), 0.0);
        assert_eq!(clamp_ratio(f64::NAN), 0.0);
    }
}

// ============================================================================
// WidgetHandle / NodeHandle / CustomAdapter 单元测试（需要 markup feature）
// ============================================================================
//
// WidgetHandle 默认 panic 测试需要真实 `Ctx`（trait 签名要求，即使 panic! 在函数体最
// 前面就返回）。Runtime 生命周期阻止我们从 crate 内部测试直接构造 Ctx，所以这些测试
// 挪到 `tests/widget_handle.rs`（集成测试有 Runtime，且 WidgetHandle 公开路径可用）。
//
// util.rs 这里只测不依赖 Runtime 的类型：NodeHandle / CustomAdapter。

#[cfg(all(test, feature = "markup"))]
mod widget_handle_tests {
    use super::*;
    use crate::dom::Element;

    // ========================================================================
    // NodeHandle — 纯 Element 包装
    // ========================================================================

    #[test]
    fn node_handle_reports_structure_node() {
        let node = Element::null();
        let h = NodeHandle(node);
        assert_eq!(h.kind(), "结构节点");
        assert_eq!(h.node(), node);
        assert_eq!(h.content_parent(), node);
    }

    // ========================================================================
    // CustomAdapter — kind / node / content_parent 转发
    // ========================================================================

    #[derive(Default)]
    struct StaticSpy;
    impl CustomWidget for StaticSpy {
        fn node(&self) -> Element {
            Element::null()
        }
        fn content_parent(&self) -> Element {
            Element::null()
        }
    }

    #[test]
    fn custom_adapter_reports_custom_kind() {
        let adapter = CustomAdapter(Box::new(StaticSpy));
        assert_eq!(adapter.kind(), "<自定义>");
    }

    #[test]
    fn custom_adapter_forwards_node_and_content_parent() {
        let adapter = CustomAdapter(Box::new(StaticSpy));
        assert_eq!(adapter.node(), Element::null());
        assert_eq!(adapter.content_parent(), Element::null());
    }

    // ========================================================================
    // WidgetHandle 默认布尔 / Option 返回值（不触达 cx）
    // ========================================================================

    struct DumbWidget;
    impl WidgetHandle for DumbWidget {
        fn kind(&self) -> &'static str {
            "<Dumb>"
        }
        fn node(&self) -> Element {
            Element::null()
        }
    }

    #[test]
    fn default_content_parent_returns_node() {
        let w = DumbWidget;
        assert_eq!(w.content_parent(), w.node());
    }

    #[test]
    fn default_bool_methods_return_false_or_none() {
        let w = DumbWidget;
        assert!(!w.is_text_input(Element::null()));
        assert!(w.is_expanded(&crate::dom::Dom::new()).is_none());
        assert!(w.index_of(Element::null()).is_none());
        assert!(w.selected_index().is_none());
        assert!(w.mark_root(0).is_none());
        assert!(w.row_node(0).is_none());
    }
}
