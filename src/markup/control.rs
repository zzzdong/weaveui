//! 绑定层统一的控件句柄。
//!
//! XML 里每个标签构造出的控件都收进 [`Control`]，这样绑定代码只认五种写入
//! （文本 / 字符串 / 数值 / 布尔 / 显隐），不必为每个控件生成一套 setter 调用。
//!
//! `Control` 自己记住两件事：**XML 的样式声明**（主题切换后要重放）与**显隐状态**
//! （`<if>` 的 `test` 绑定写在这里，不能被 `sync` 抹掉）。

use crate::dom::{Display, Dom, Element, Style};
use crate::widget::{
    Alert, Avatar, Badge, Breadcrumb, Button, Card, Checkbox, Collapse, Ctx, Drawer, Empty, Input, InputNumber, Link,
    List, Loading, Pagination, Progress, RadioGroup, Select, Slider, Statistic, Steps, Switch, Table, TableRowData,
    Tabs, Tag, TagInput, Text, TreeSelect,
};

use super::custom::CustomWidget;
use super::{build, style};

/// 结构节点的**主题基线**：`sync` 时按当前主题重算。
///
/// 结构节点没有自己的 `Widget::sync`，但它们的默认值（容器背景、分割线颜色、滚动条
/// token 色、默认字体）是构建期从主题求值得到的。不在这里重算，换主题后它们会
/// 永远停在旧主题的像素上。
#[derive(Clone)]
pub(crate) enum Baseline {
    /// 非结构控件：基线由控件自己的 `sync` 重建。
    None,
    Div,
    Column,
    Row,
    Grid,
    Center,
    Scroll,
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
    inner: Inner,
    /// 原始样式声明（`(属性名, 属性值)`），`sync` 时重放。
    style: Vec<(String, String)>,
    /// 显隐绑定的三态：`None` = XML 没声明（保留 `<Div display="none">` 等声明），
    /// `Some` = `<if test>` 显式写入，优先于 XML 的 `display`。
    visible: Option<bool>,
    /// 结构节点的主题基线。
    baseline: Baseline,
    /// 分页器当前页的视图缓存（帮助 `index_of` / `page_root` 在无 `Ctx` 的上下文里工作）。
    page: usize,
}

pub(crate) enum Inner {
    Node(Element),
    Text(Text),
    Button(Button),
    Tag(Tag),
    Badge(Badge),
    Avatar(Avatar),
    Link(Link),
    Loading(Loading),
    Progress(Progress),
    Statistic(Statistic),
    Input(Input),
    InputNumber(InputNumber),
    Switch(Switch),
    Checkbox(Checkbox),
    Slider(Slider),
    Select(Select),
    Tabs(Tabs),
    Alert(Alert),
    Card(Card),
    Collapse(Collapse),
    Empty(Empty),
    List(List),
    RadioGroup(RadioGroup),
    Steps(Steps),
    Pagination(Pagination),
    Breadcrumb(Breadcrumb),
    Drawer(Drawer),
    TagInput(TagInput),
    TreeSelect(TreeSelect),
    Table(Table),
    Custom(Box<dyn CustomWidget>),
}

impl Control {
    pub(crate) fn new(inner: Inner, style: Vec<(String, String)>) -> Self {
        Self {
            inner,
            style,
            visible: None,
            baseline: Baseline::None,
            page: 1,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn with_page(mut self, page: usize) -> Self {
        self.page = page.max(1);
        self
    }

    /// 结构节点（无控件对象，但有主题基线要重算）。
    pub(crate) fn structural(node: Element, style: Vec<(String, String)>, baseline: Baseline) -> Self {
        Self {
            inner: Inner::Node(node),
            style,
            visible: None,
            baseline,
            page: 1,
        }
    }

    /// 自定义标签构造出的控件（`markup::register_custom`）。
    pub(crate) fn custom(widget: Box<dyn CustomWidget>, style: Vec<(String, String)>) -> Self {
        Self {
            inner: Inner::Custom(widget),
            style,
            visible: None,
            baseline: Baseline::None,
            page: 1,
        }
    }

    /// 是否自定义标签：样式 / 提示由控件自己在 `build` 里应用。
    pub(crate) fn is_custom(&self) -> bool {
        matches!(self.inner, Inner::Custom(_))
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
        match &self.inner {
            Inner::Node(id) => *id,
            Inner::Text(t) => t.root,
            Inner::Button(b) => b.root,
            Inner::Tag(t) => t.root,
            Inner::Badge(b) => b.root,
            Inner::Avatar(a) => a.root,
            Inner::Link(l) => l.root,
            Inner::Loading(l) => l.root,
            Inner::Progress(p) => p.root,
            Inner::Statistic(s) => s.root,
            Inner::Input(f) => f.root,
            Inner::InputNumber(n) => n.root,
            Inner::Switch(s) => s.root,
            Inner::Checkbox(c) => c.root,
            Inner::Slider(s) => s.root,
            Inner::Select(s) => s.root,
            Inner::Tabs(t) => t.root,
            Inner::Alert(a) => a.root,
            Inner::Card(c) => c.root,
            Inner::Collapse(c) => c.root,
            Inner::Empty(e) => e.root,
            Inner::List(l) => l.root,
            Inner::RadioGroup(r) => r.root,
            Inner::Steps(s) => s.root,
            Inner::Pagination(p) => p.root,
            Inner::Breadcrumb(b) => b.root,
            Inner::Drawer(d) => d.root,
            Inner::TagInput(t) => t.root,
            Inner::TreeSelect(t) => t.root,
            Inner::Table(t) => t.root,
            Inner::Custom(c) => c.node(),
        }
    }

    /// 子节点应该挂到哪个节点：绝大多数是根节点，`Card` 是内容区。
    ///
    /// XML 的作者不需要知道这件事——`<Card>` 里的子元素自动进入 body。
    #[must_use]
    pub fn content_parent(&self) -> Element {
        match &self.inner {
            Inner::Card(card) => card.body,
            Inner::Collapse(collapse) => collapse.content,
            Inner::Drawer(drawer) => drawer.panel,
            Inner::Custom(custom) => custom.content_parent(),
            _ => self.node(),
        }
    }

    /// `key` 是否是这个控件内部的文本输入节点。
    ///
    /// `InputNumber` 的文本变化来自内部 `Input`，键是内部节点的 `Element`，
    /// 不是控件根；绑定层据此把 `TextChanged` 映射回 `on-change`。
    #[must_use]
    pub fn is_text_input(&self, key: Element) -> bool {
        match &self.inner {
            Inner::Input(field) => field.root == key,
            Inner::InputNumber(number) => number.input_root() == key,
            _ => false,
        }
    }

    /// 命中步进按钮时执行一次步进，返回新的文本值；不是步进按钮返回 `None`。
    ///
    /// 绑定层在 `dispatch` 前调用它：把 `Click` 归一化成 `TextChanged`，
    /// 后续 `on-change` 动作就能像手输文本一样拿到新值。
    #[must_use]
    pub fn step_from_click(&self, cx: &mut Ctx<'_>, key: Element) -> Option<String> {
        let Inner::InputNumber(number) = &self.inner else {
            return None;
        };
        let delta = if number.is_inc(key) {
            1.0
        } else if number.is_dec(key) {
            -1.0
        } else {
            return None;
        };
        number.step(cx, delta);
        Some(number.value(cx).to_string())
    }

    /// 写文本（`text` 绑定）。字符串化由调用方完成。
    pub fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        match &mut self.inner {
            Inner::Text(text) => text.set_text(cx, value),
            Inner::Button(button) => button.set_label(cx, value),
            Inner::Tag(tag) => tag.set_text(cx, value),
            Inner::Avatar(avatar) => avatar.set_text(cx, value),
            Inner::Loading(loading) => loading.set_message(cx, Some(value)),
            Inner::Statistic(statistic) => statistic.set_value(cx, value),
            Inner::Alert(alert) => alert.set_text(cx, value),
            Inner::Link(_) => panic!("<Link> 不支持 text 绑定（文案只在构造期生效）"),
            Inner::Custom(custom) => custom.set_text(cx, value),
            other => panic!("{} 不支持 text 绑定", kind_of(other)),
        }
    }

    /// 用主题 token 写文字色（仅 `<Text>` 控件）。
    pub fn set_color(&mut self, cx: &mut Ctx<'_>, token: crate::widget::TextToken) {
        match &mut self.inner {
            Inner::Text(text) => text.set_color(cx, token),
            other => panic!("{} 不支持 color 绑定", kind_of(other)),
        }
    }

    /// 用原始颜色值写文字色（仅 `<Text>` 控件）。
    pub fn set_color_value(&mut self, cx: &mut Ctx<'_>, color: crate::geom::Color) {
        match &mut self.inner {
            Inner::Text(text) => text.set_color_value(cx, color),
            other => panic!("{} 不支持 color_value 绑定", kind_of(other)),
        }
    }

    /// 写输入框文本（`value` 绑定 + 字符串字段）。
    pub fn set_str(&mut self, cx: &mut Ctx<'_>, value: &str) {
        match &mut self.inner {
            Inner::Input(field) => field.set_value(cx, value),
            Inner::Custom(custom) => custom.set_str(cx, value),
            other => panic!("{} 不支持字符串 value 绑定", kind_of(other)),
        }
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
        match &mut self.inner {
            Inner::Slider(slider) => slider.set_value(cx, value),
            Inner::Progress(progress) => progress.set_value(cx, value),
            Inner::InputNumber(number) => number.set_value(cx, value),
            Inner::Steps(steps) => steps.set_current(cx, index(value)),
            Inner::Pagination(pagination) => {
                self.page = index(value).max(1);
                pagination.set_page(cx, self.page);
            }
            // `selected="{index}"`：把"该选第几个"也走同一条数值写入
            Inner::Tabs(tabs) => tabs.select(cx, index(value)),
            Inner::Select(select) => select.select(cx, index(value)),
            Inner::RadioGroup(group) => group.select(cx, index(value)),
            Inner::List(list) => list.select(cx, Some(index(value))),
            Inner::Badge(badge) => {
                let count = if value.is_finite() {
                    Some(value.max(0.0).round() as u32)
                } else {
                    None
                };
                badge.set_count(cx, count);
            }
            Inner::Custom(custom) => custom.set_number(cx, value),
            other => panic!("{} 不支持数值 value 绑定", kind_of(other)),
        }
    }

    /// 写布尔（`on` / `checked` 绑定）。
    pub fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        match &mut self.inner {
            Inner::Switch(switch) => switch.set_on(cx, value),
            Inner::Checkbox(checkbox) => checkbox.set_checked(cx, value),
            Inner::Drawer(drawer) => {
                if value {
                    drawer.open(cx);
                } else {
                    drawer.close(cx);
                }
            }
            Inner::Custom(custom) => custom.set_bool(cx, value),
            other => panic!("{} 不支持 on/checked/open 绑定", kind_of(other)),
        }
    }

    /// 写启用态（`disabled` 绑定，取反）。
    pub fn set_enabled(&mut self, cx: &mut Ctx<'_>, enabled: bool) {
        match &mut self.inner {
            Inner::Button(button) => button.set_disabled(cx, !enabled),
            Inner::Input(field) => field.set_disabled(cx, !enabled),
            Inner::Custom(custom) => custom.set_enabled(cx, enabled),
            other => panic!("{} 不支持 disabled 绑定", kind_of(other)),
        }
    }

    /// 按钮激活态（工具栏开关按钮用）；其它控件 panic。
    pub fn set_active(&mut self, cx: &mut Ctx<'_>, active: bool) {
        match &self.inner {
            Inner::Button(button) => button.set_active(cx, active),
            other => panic!("{} 不支持激活态", kind_of(other)),
        }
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
        match &mut self.inner {
            Inner::Table(table) => table.set_rows(cx, rows),
            inner => panic!("{} 不支持 rows 绑定", kind_of(inner)),
        }
    }

    /// 折叠面板当前是否展开（其它控件返回 `None`）。
    #[must_use]
    pub fn is_expanded(&self, store: &Dom) -> Option<bool> {
        match &self.inner {
            Inner::Collapse(collapse) => Some(collapse.is_expanded(store)),
            _ => None,
        }
    }

    /// 主题变化：先重建主题基线（结构节点也走这条路），再让控件重写自管样式，
    /// 最后重放 XML 声明与显隐——顺序不能换，否则 XML 覆盖值会被基线冲掉。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        if let Inner::Custom(widget) = &mut self.inner {
            widget.sync(cx);
            // Custom 控件先写 baseline（新主题），再重放 XML style override 覆盖。
            // 以前只调 widget.sync 不 apply style → 主题 dirty 后 XML override 被吃掉。
            let node = self.node();
            style::apply(cx, node, self.style.as_slice());
        } else {
            let node = self.node();
            build::rebase(cx, node, &self.baseline);
            style::apply(cx, node, self.style.as_slice());
        }
        self.write_display(cx);
    }

    /// 复合控件的行节点 → 下标（动作载荷）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        match &self.inner {
            Inner::Tabs(tabs) => tabs.index_of(node),
            Inner::Select(select) => select.option_at(node),
            Inner::List(list) => list.index_of(node),
            Inner::RadioGroup(group) => group.index_of(node),
            Inner::Pagination(pagination) => pagination.index_of(node, self.page),
            _ => None,
        }
    }

    /// 复合控件当前选中项（读控件状态；VM 侧的"该选哪个"另说）。
    #[must_use]
    pub fn selected_index(&self) -> Option<usize> {
        match &self.inner {
            Inner::Pagination(_) => Some(self.page),
            _ => None,
        }
    }

    /// 步骤条第 `index` 个标记节点。
    #[must_use]
    pub fn mark_root(&self, index: usize) -> Option<Element> {
        match &self.inner {
            Inner::Steps(steps) => steps.mark_root(index),
            _ => None,
        }
    }

    /// 复合控件的第 `index` 个行节点（动作反查、锚定浮层、测试用）。
    #[must_use]
    pub fn row_node(&self, index: usize) -> Option<Element> {
        match &self.inner {
            Inner::Tabs(tabs) => tabs.row_root(index),
            Inner::Select(select) => select.option_root(index),
            Inner::List(list) => list.row_root(index),
            Inner::RadioGroup(group) => group.row_root(index),
            Inner::Pagination(pagination) => pagination.page_root(index, self.page),
            _ => None,
        }
    }

    /// 复合控件选中某一项（宿主拿到 `Action::Pick(index)` 后调用）。
    ///
    /// `None` 对 `List` 表示取消选中；其余控件没有"空选中"状态，会 panic。
    pub fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        let Some(index) = index else {
            // 只有 `List` 有"空选中"状态。
            if let Inner::List(list) = &mut self.inner {
                list.select(cx, None);
                return;
            }
            panic!("{} 没有空选中状态，`choose` 需要具体下标", kind_of(&self.inner));
        };
        match &mut self.inner {
            Inner::Tabs(tabs) => tabs.select(cx, index),
            Inner::Select(select) => select.select(cx, index),
            Inner::RadioGroup(group) => group.select(cx, index),
            Inner::List(list) => list.select(cx, Some(index)),
            Inner::Pagination(pagination) => {
                self.page = index.max(1);
                pagination.set_page(cx, self.page);
            }
            other => panic!("{} 不支持选择", kind_of(other)),
        }
    }

    fn write_display(&mut self, cx: &mut Ctx<'_>) {
        // 没有显隐绑定时保留 XML 自己的 `display`（构造期已经写进样式，`sync` 会重放）。
        let Some(visible) = self.visible else {
            return;
        };
        if let Inner::Custom(widget) = &mut self.inner {
            widget.set_visible(cx, visible);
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

fn kind_of(inner: &Inner) -> &'static str {
    match inner {
        Inner::Node(_) => "结构节点",
        Inner::Text(_) => "<Text>",
        Inner::Button(_) => "<Button>",
        Inner::Tag(_) => "<Tag>",
        Inner::Badge(_) => "<Badge>",
        Inner::Avatar(_) => "<Avatar>",
        Inner::Link(_) => "<Link>",
        Inner::Loading(_) => "<Loading>",
        Inner::Progress(_) => "<Progress>",
        Inner::Statistic(_) => "<Statistic>",
        Inner::Input(_) => "<Input>",
        Inner::InputNumber(_) => "<InputNumber>",
        Inner::Switch(_) => "<Switch>",
        Inner::Checkbox(_) => "<Checkbox>",
        Inner::Slider(_) => "<Slider>",
        Inner::Select(_) => "<Select>",
        Inner::Tabs(_) => "<Tabs>",
        Inner::Alert(_) => "<Alert>",
        Inner::Card(_) => "<Card>",
        Inner::Collapse(_) => "<Collapse>",
        Inner::Empty(_) => "<Empty>",
        Inner::List(_) => "<List>",
        Inner::RadioGroup(_) => "<RadioGroup>",
        Inner::Steps(_) => "<Steps>",
        Inner::Pagination(_) => "<Pagination>",
        Inner::Breadcrumb(_) => "<Breadcrumb>",
        Inner::Drawer(_) => "<Drawer>",
        Inner::TagInput(_) => "<TagInput>",
        Inner::TreeSelect(_) => "<TreeSelect>",
        Inner::Table(_) => "<Table>",
        Inner::Custom(_) => "<自定义>",
    }
}

/// 数值 → 下标（负数与非有限值归零）。
fn index(value: f64) -> usize {
    if value.is_finite() {
        value.max(0.0).round() as usize
    } else {
        0
    }
}
