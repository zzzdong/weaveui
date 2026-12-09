//! 绑定层统一的控件句柄。
//!
//! XML 里每个标签构造出的控件都收进 [`Control`]，这样绑定代码只认五种写入
//! （文本 / 字符串 / 数值 / 布尔 / 显隐），不必为每个控件生成一套 setter 调用。
//!
//! `Control` 自己记住两件事：**XML 的样式声明**（主题切换后要重放）与**显隐状态**
//! （`<if>` 的 `test` 绑定写在这里，不能被 `sync` 抹掉）。

use crate::dom::{Display, Dom, Element, Style};
use crate::widget::controls::ContainerKind;
use crate::widget::controls::util::CustomWidget;
use crate::widget::{Ctx, TableRowData};

use super::{build, style};

// ============================================================================
// WidgetHandle / NodeHandle / CustomAdapter —— 已迁到 widget::controls::util
// ============================================================================
// 这里 re-export 保持 crate::markup::WidgetHandle 等公开路径不变。

pub use crate::widget::controls::util::WidgetHandle;
pub(crate) use crate::widget::controls::util::{CustomAdapter, NodeHandle};

/// 结构节点的**主题基线**：`sync` 时按当前主题重算。
///
/// 结构节点没有自己的 `Widget::sync`，但它们的默认值（容器背景、分割线颜色、滚动条
/// token 色、默认字体）是构建期从主题求值得到的。不在这里重算，换主题后它们会
/// 永远停在旧主题的像素上。
#[derive(Clone)]
pub(crate) enum Baseline {
    /// 非结构控件：基线由控件自己的 `sync` 重建。
    None,
    /// 透明包装层（`<Div>` / `<if>` / `<for>`）：与纵向容器同布局，但没有容器背景。
    Div,
    /// 容器结构节点：布局与背景都来自 [`ContainerKind`]（与控件实例同一份定义）。
    Container(ContainerKind),
    Divider,
    /// 文本：默认字体来自 `@token`，颜色来自 `TextToken::Primary`。
    Text {
        /// `font` 属性的原始值（`@token` 形式）；`None` 用主题默认正文字体。
        font: Option<String>,
    },
}

/// 结构节点的主题基线句柄。
///
/// 根元素不生成 `Control` 字段（`view.root` 只承载 `Element`），但它的基线同样要在
/// 主题切换时重算。宏只负责保存与重放这个不透明句柄，不解释内部。
#[doc(hidden)]
#[derive(Clone)]
pub struct Structural {
    node: Element,
    baseline: Baseline,
}

impl Structural {
    pub(crate) fn new(node: Element, baseline: Baseline) -> Self {
        Self { node, baseline }
    }

    /// 按当前主题重算基线（语义与 `Control::sync` 的第一步相同）。
    pub fn rebase(&self, cx: &mut Ctx<'_>) {
        build::rebase(cx, self.node, &self.baseline);
    }
}

/// 一个 XML 元素构造出的控件（或纯结构节点）。
pub struct Control {
    inner: Box<dyn WidgetHandle>,
    /// 原始样式声明（`(属性名, 属性值)`），`sync` 时重放。
    style: Vec<(String, String)>,
    /// 显隐绑定的三态：`None` = XML 没声明（保留 `<Div display="none">` 等声明），
    /// `Some` = `<if test>` 显式写入，优先于 XML 的 `display`。
    visible: Option<bool>,
    /// 结构节点的主题基线。
    baseline: Baseline,
}

impl Control {
    pub(crate) fn new(inner: Box<dyn WidgetHandle>, style: Vec<(String, String)>) -> Self {
        Self {
            inner,
            style,
            visible: None,
            baseline: Baseline::None,
        }
    }

    /// 结构节点（无控件对象，但有主题基线要重算）。
    pub(crate) fn structural(node: Element, style: Vec<(String, String)>, baseline: Baseline) -> Self {
        Self {
            inner: Box::new(NodeHandle(node)),
            style,
            visible: None,
            baseline,
        }
    }

    /// 自定义标签构造出的控件（`markup::register_custom`）。
    pub(crate) fn custom(widget: Box<dyn CustomWidget>, style: Vec<(String, String)>) -> Self {
        Self {
            inner: Box::new(CustomAdapter(widget)),
            style,
            visible: None,
            baseline: Baseline::None,
        }
    }

    /// 是否自定义标签：样式 / 提示由控件自己在 `build` 里应用。
    pub(crate) fn is_custom(&self) -> bool {
        self.inner.kind() == "<自定义>"
    }

    /// 附加主题基线（文本等由构造函数产出的节点用）。
    pub(crate) fn with_baseline(mut self, baseline: Baseline) -> Self {
        self.baseline = baseline;
        self
    }

    /// 本控件节点的主题基线（根元素据此生成 [`Structural`]）。
    pub(crate) fn baseline(&self) -> Baseline {
        self.baseline.clone()
    }

    /// 控件根节点。
    #[must_use]
    pub fn node(&self) -> Element {
        self.inner.node()
    }

    /// 子节点应该挂到哪个节点：绝大多数是根节点，`Card` 是内容区。
    ///
    /// XML 的作者不需要知道这件事——`<Card>` 里的子元素自动进入 body。
    #[must_use]
    pub fn content_parent(&self) -> Element {
        self.inner.content_parent()
    }

    /// `key` 是否是这个控件内部的文本输入节点。
    ///
    /// `InputNumber` 的文本变化来自内部 `Input`，键是内部节点的 `Element`，
    /// 不是控件根；绑定层据此把 `TextChanged` 映射回 `on-change`。
    #[must_use]
    pub fn is_text_input(&self, key: Element) -> bool {
        self.inner.is_text_input(key)
    }

    /// 命中步进按钮时执行一次步进，返回新的文本值；不是步进按钮返回 `None`。
    ///
    /// 绑定层在 `dispatch` 前调用它：把 `Click` 归一化成 `TextChanged`，
    /// 后续 `on-change` 动作就能像手输文本一样拿到新值。
    #[must_use]
    pub fn step_from_click(&self, cx: &mut Ctx<'_>, key: Element) -> Option<String> {
        self.inner.step_from_click(cx, key)
    }

    /// 写文本（`text` 绑定）。字符串化由调用方完成。
    pub fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        self.inner.set_text(cx, value);
    }

    /// 用主题 token 写文字色（仅 `<Text>` 控件）。
    pub fn set_color(&mut self, cx: &mut Ctx<'_>, token: crate::widget::TextToken) {
        self.inner.set_color(cx, token);
    }

    /// 用原始颜色值写文字色（仅 `<Text>` 控件）。
    pub fn set_color_value(&mut self, cx: &mut Ctx<'_>, color: crate::geom::Color) {
        self.inner.set_color_value(cx, color);
    }

    /// 写输入框文本（`value` 绑定 + 字符串字段）。
    pub fn set_str(&mut self, cx: &mut Ctx<'_>, value: &str) {
        self.inner.set_str(cx, value);
    }

    /// 写一个"类型未知"的值（重复区行模板的 `value` 绑定）。
    ///
    /// 单条 VM 绑定的字段类型在宏展开时已知，会直接调 [`Control::set_str`] /
    /// [`Control::set_number`]；只有行模板（数据项类型对宏不可见）走这里。
    pub fn set_value<V: ControlValue>(&mut self, cx: &mut Ctx<'_>, value: V) {
        value.write(self, cx);
    }

    /// 写数值（`value` 绑定 + 数值字段）。
    pub fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.inner.set_number(cx, value);
    }

    /// 写布尔（`on` / `checked` 绑定）。
    pub fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        self.inner.set_bool(cx, value);
    }

    /// 写启用态（`disabled` 绑定，取反）。
    pub fn set_enabled(&mut self, cx: &mut Ctx<'_>, enabled: bool) {
        self.inner.set_enabled(cx, enabled);
    }

    /// 按钮激活态（工具栏开关按钮用）；其它控件 panic。
    pub fn set_active(&mut self, cx: &mut Ctx<'_>, active: bool) {
        self.inner.set_active(cx, active);
    }

    /// 写显隐（`<if test>`）。切 `display`，子树保留。
    pub fn set_visible(&mut self, cx: &mut Ctx<'_>, visible: bool) {
        if self.visible == Some(visible) {
            return;
        }
        self.visible = Some(visible);
        self.write_display(cx);
    }

    /// 写 Table 行数据（列定义保持不变）。
    pub fn set_rows(&mut self, cx: &mut Ctx<'_>, rows: Vec<TableRowData>) {
        self.inner.set_rows(cx, rows);
    }

    /// 折叠面板当前是否展开（其它控件返回 `None`）。
    #[must_use]
    pub fn is_expanded(&self, store: &Dom) -> Option<bool> {
        self.inner.is_expanded(store)
    }

    /// 主题变化：先重建主题基线（结构节点也走这条路），再让控件重写自管样式，
    /// 最后重放 XML 声明与显隐——顺序不能换，否则 XML 覆盖值会被基线冲掉。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        let node = self.node();
        if self.inner.kind() == "<自定义>" {
            self.inner.sync(cx);
            style::apply(cx, node, self.style.as_slice());
        } else {
            build::rebase(cx, node, &self.baseline);
            style::apply(cx, node, self.style.as_slice());
        }
        self.write_display(cx);
    }

    /// 复合控件的行节点 → 下标（动作载荷）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.inner.index_of(node)
    }

    /// 复合控件当前选中项（读控件状态；VM 侧的"该选哪个"另说）。
    #[must_use]
    pub fn selected_index(&self) -> Option<usize> {
        self.inner.selected_index()
    }

    /// 步骤条第 `index` 个标记节点。
    #[must_use]
    pub fn mark_root(&self, index: usize) -> Option<Element> {
        self.inner.mark_root(index)
    }

    /// 复合控件的第 `index` 个行节点（动作反查、锚定浮层、测试用）。
    #[must_use]
    pub fn row_node(&self, index: usize) -> Option<Element> {
        self.inner.row_node(index)
    }

    /// 运行时替换选项集（`Select` / `Tabs`）；其它控件 panic。
    pub fn set_items(&mut self, cx: &mut Ctx<'_>, items: &[&str]) {
        self.inner.set_items(cx, items);
    }

    /// 复合控件选中某一项（宿主拿到 `Action::Pick(index)` 后调用）。
    ///
    /// `None` 对 `List` 表示取消选中；其余控件没有"空选中"状态，会 panic。
    pub fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        self.inner.choose(cx, index);
    }

    fn write_display(&mut self, cx: &mut Ctx<'_>) {
        // 没有显隐绑定时保留 XML 自己的 `display`（构造期已经写进样式，`sync` 会重放）。
        let Some(visible) = self.visible else {
            return;
        };
        if self.inner.kind() == "<自定义>" {
            self.inner.set_visible(cx, visible);
            return;
        }
        let node = self.node();
        let Some(current) = cx.node(node).map(|n| Style {
            layout: *n.layout_style(),
            visual: n.visual().clone(),
        }) else {
            return;
        };
        let display = if visible { Display::Flex } else { Display::None };
        if current.layout.display == display {
            return;
        }
        let mut style = current;
        style.layout.display = display;
        cx.set_layout(node, style.layout);
        cx.set_visual(node, style.visual);
    }
}

/// 行模板 `value` 绑定的类型擦除：按值的类型选择"写字符串"还是"写数值"。
///
/// 不给 `bool` 实现：布尔应该用 `on` / `checked`，否则会被当成 0/1 写进滑块。
pub trait ControlValue {
    /// 把值写入控件。
    fn write(self, control: &mut Control, cx: &mut Ctx<'_>);
}

impl ControlValue for String {
    fn write(self, control: &mut Control, cx: &mut Ctx<'_>) {
        control.set_str(cx, &self);
    }
}

impl ControlValue for &str {
    fn write(self, control: &mut Control, cx: &mut Ctx<'_>) {
        control.set_str(cx, self);
    }
}

impl ControlValue for std::sync::Arc<str> {
    fn write(self, control: &mut Control, cx: &mut Ctx<'_>) {
        control.set_str(cx, &self);
    }
}

impl ControlValue for f64 {
    fn write(self, control: &mut Control, cx: &mut Ctx<'_>) {
        control.set_number(cx, self);
    }
}

impl ControlValue for f32 {
    fn write(self, control: &mut Control, cx: &mut Ctx<'_>) {
        control.set_number(cx, f64::from(self));
    }
}

macro_rules! int_values {
    ($($ty:ty),* $(,)?) => {
        $(
            impl ControlValue for $ty {
                fn write(self, control: &mut Control, cx: &mut Ctx<'_>) {
                    control.set_number(cx, self as f64);
                }
            }
        )*
    };
}

int_values!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
