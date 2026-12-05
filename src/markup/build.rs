//! XML → DOM 物化。
//!
//! 标签就是现有控件的构造函数：`<Button>` 调 `Button::build`，`<Slider>` 调
//! `Slider::build`……这样主题、默认尺寸、视觉状态机、原语行为都不会出现第二套实现。
//!
//! 物化只跑一次；产出的 [`Built`] 把「`id` → 句柄」交给生成的 View 结构体持有。

use std::collections::HashMap;
use std::sync::Arc;

use roxmltree::Node as Xml;

use crate::dom::{
    AlignItems, DismissPolicy, Display, Element, FlexDirection, FontSpec, Icon, JustifyContent, NodeData, OverlaySpec,
    RawCommand, ScrollAxis, ScrollbarDecl, ScrollbarVisibility, Style, TextVerticalAnchor,
};
use crate::widget::{
    Alert, AlertTheme, Avatar, Badge, BgToken, BorderToken, Breadcrumb, Button, ButtonVariant, Card, Center, Checkbox,
    Collapse, Column, ControlTone, Ctx, Divider, Drawer, DrawerSide, Empty, FontToken, Grid, Input, InputNumber, Link,
    List, Loading, MiscToken, Pagination, Progress, RadioGroup, Row, Select, Slider, Statistic, Steps, Switch, Table,
    TableColumn, Tabs, TabsTheme, Tag, TagInput, Text, TextToken, TokenValue, TreeNode, TreeSelect, UiTheme,
};

use super::control::{Baseline, Control, Inner, Structural};
use super::custom;
use super::style;

/// XML 声明的事件种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum EventKind {
    Click,
    Change,
}

/// 一条 XML 声明的事件动作。
#[derive(Debug, Clone, Copy)]
pub struct Action<'a, 'b> {
    /// 事件属性里写的动作名（`on-click="NewConnection"`）。
    pub name: &'a str,
    /// 复合控件被点中的行下标（`Tabs` / `Select` / `List`）。
    pub index: Option<usize>,
    /// `TextChanged` 携带的新文本。
    pub value: Option<&'b str>,
}

/// 物化结果：根节点 + `id` 到句柄的索引。
pub struct Built {
    root: Element,
    nodes: HashMap<String, Control>,
    /// 事件声明：`(节点, 事件种类) → 动作名`。
    actions: HashMap<(Element, EventKind), String>,
    /// 根元素的主题基线：根不生成 `Control` 字段，但主题切换仍要重算。
    root_structural: Structural,
}

impl Built {
    /// 根节点（根元素本身，不额外包一层）。
    #[must_use]
    pub fn root(&self) -> Element {
        self.root
    }

    /// 根元素的主题基线句柄（生成的视图保存它在 `sync` 里重放）。
    #[must_use]
    pub fn root_structural(&self) -> Structural {
        self.root_structural.clone()
    }

    /// 按 `id` 读节点（可 repeat 调用，动作表用）。
    ///
    /// # Panics
    /// `id` 不存在，或已被 [`Built::take`] 取走时 panic。
    #[must_use]
    pub fn node(&self, id: &str) -> Element {
        self.nodes
            .get(id)
            .unwrap_or_else(|| panic!("{}", missing(id, &self.nodes)))
            .node()
    }

    /// 取走句柄所有权（生成的 View 字段用）。
    ///
    /// # Panics
    /// `id` 不存在时 panic。
    pub fn take(&mut self, id: &str) -> Control {
        self.nodes
            .remove(id)
            .unwrap_or_else(|| panic!("{}", missing(id, &self.nodes)))
    }

    /// 按 `id` 借出一个可写控件（宿主运行期更新绑定用）。
    ///
    /// 句柄仍留在 `Built` 里，主题 `sync` 会继续覆盖它。
    #[must_use]
    pub fn control_mut(&mut self, id: &str) -> Option<&mut Control> {
        self.nodes.get_mut(id)
    }

    /// 解析一条命令对应的 XML 事件动作。
    ///
    /// - 按钮等控件根上的 `on-click`：命中即返回动作名；
    /// - `Tabs` / `Select` / `List` 的行点击：按 `on-change` 声明返回动作名 + 行下标；
    /// - 输入框的 `TextChanged`：按 `on-change` 返回动作名 + 新文本。
    #[must_use]
    pub fn action_of<'a, 'b>(&'a self, command: &'b RawCommand) -> Option<Action<'a, 'b>> {
        match command {
            RawCommand::Click { key: Some(key), .. } => {
                if let Some(name) = self.actions.get(&(*key, EventKind::Click)) {
                    return Some(Action {
                        name,
                        index: None,
                        value: None,
                    });
                }
                for control in self.nodes.values() {
                    if let Some(index) = control.index_of(*key)
                        && let Some(name) = self.actions.get(&(control.node(), EventKind::Change))
                    {
                        return Some(Action {
                            name,
                            index: Some(index),
                            value: None,
                        });
                    }
                }
                None
            }
            RawCommand::TextChanged { key, value, .. } => {
                self.actions.get(&(*key, EventKind::Change)).map(|name| Action {
                    name,
                    index: None,
                    value: Some(value),
                })
            }
            _ => None,
        }
    }

    /// 主题变化：重算根基线并让所有 `Control` 幂等重放自己的样式与显隐。
    ///
    /// 持有 `Built` 的宿主在 `Component::sync` 里调用它即可；根节点本身也在
    /// `nodes` 里（声明了 `id` 时），因此不需要额外处理。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.root_structural.rebase(cx);
        for control in self.nodes.values_mut() {
            control.sync(cx);
        }
    }
}

fn missing(id: &str, nodes: &HashMap<String, Control>) -> String {
    let mut known: Vec<&str> = nodes.keys().map(String::as_str).collect();
    known.sort_unstable();
    format!("XML 里没有可用的 id=\"{id}\"（已有：{known:?}）")
}

/// 解析 XML 并在 `cx` 当前 Widget 名下物化整棵子树。
///
/// 根元素必须是容器（`Div/Column/Row/Grid/Center/Scroll`）：`Widget::build` 没有父节点，
/// 根只能 `create` 出来。
///
/// # Panics
/// XML 语法错误、未知标签、非法属性值时 panic（构建期失败，不做静默降级）。
pub fn build(cx: &mut Ctx<'_>, xml: &str) -> Built {
    let doc = roxmltree::Document::parse(xml).unwrap_or_else(|error| panic!("XML 解析失败：{error}"));
    let root = doc.root_element();
    let tag = root.tag_name().name();
    let attrs = attrs_of(root);

    // 根与嵌套走同一套基线：两条物化路径各自设默认值曾导致 `<Column>` 作为根时
    // 缺少 `align-items: stretch`，与嵌套写法的布局结果不一致。
    let root_control = match tag {
        "Div" => {
            let node = cx.create(NodeData::Div);
            container_defaults(cx, node, "Div");
            Control::structural(node, attrs.clone(), Baseline::Div)
        }
        "Column" => {
            let node = cx.create(NodeData::Div);
            container_defaults(cx, node, "Column");
            Control::structural(node, attrs.clone(), Baseline::Column)
        }
        "Row" => {
            let node = cx.create(NodeData::Div);
            container_defaults(cx, node, "Row");
            Control::structural(node, attrs.clone(), Baseline::Row)
        }
        "Grid" => {
            let node = cx.create(NodeData::Div);
            container_defaults(cx, node, "Grid");
            Control::structural(node, attrs.clone(), Baseline::Grid)
        }
        "Center" => {
            let node = cx.create(NodeData::Div);
            container_defaults(cx, node, "Center");
            Control::structural(node, attrs.clone(), Baseline::Center)
        }
        "Scroll" => {
            let node = cx.create(NodeData::Scroll {
                axis: ScrollAxis::Vertical,
                scrollbar: scrollbar(cx.theme()),
            });
            container_defaults(cx, node, "Scroll");
            Control::structural(node, attrs.clone(), Baseline::Scroll)
        }
        other => panic!("XML 根元素必须是容器（Div/Column/Row/Grid/Center/Scroll），实际是 <{other}>"),
    };

    let root_id = root_control.node();
    let root_baseline = root_control.baseline();
    style::apply(cx, root_id, &attrs);
    attach_tooltip(cx, root_id, &attrs);

    let mut nodes = HashMap::new();
    let mut actions = HashMap::new();
    if let Some(id) = attr(&attrs, "id") {
        nodes.insert(id.to_owned(), root_control);
    }
    for (attribute, kind) in [("on-click", EventKind::Click), ("on-change", EventKind::Change)] {
        if let Some(name) = attr(&attrs, attribute) {
            actions.insert((root_id, kind), name.to_owned());
        }
    }
    for child in root.children().filter(Xml::is_element) {
        if is_deferred(child.tag_name().name()) {
            continue;
        }
        element(cx, root_id, child, &mut nodes, &mut actions);
    }
    Built {
        root: root_id,
        nodes,
        actions,
        root_structural: Structural::new(root_id, root_baseline),
    }
}

/// 把 XML 的根元素作为 `parent` 的子节点物化（重复区的行模板用）。
///
/// 与 [`build`] 只差"根节点从哪来"：这里用 `create_child`，因此可以反复建行。
///
/// # Panics
/// XML 语法错误、未知标签、模板根元素没有 `id` 时 panic。
pub fn build_in(cx: &mut Ctx<'_>, parent: Element, xml: &str) -> Built {
    let doc = roxmltree::Document::parse(xml).unwrap_or_else(|error| panic!("XML 解析失败：{error}"));
    let root = doc.root_element();
    let mut nodes = HashMap::new();
    let mut actions = HashMap::new();
    element(cx, parent, root, &mut nodes, &mut actions);
    let id = root
        .attribute("id")
        .unwrap_or_else(|| panic!("行模板的根元素 <{}> 需要 id", root.tag_name().name()))
        .to_owned();
    let (root_id, root_baseline) = {
        let control = nodes.get(&id).unwrap_or_else(|| panic!("行模板根节点 \"{id}\" 未登记"));
        (control.node(), control.baseline())
    };
    Built {
        root: root_id,
        nodes,
        actions,
        root_structural: Structural::new(root_id, root_baseline),
    }
}

fn element(
    cx: &mut Ctx<'_>,
    parent: Element,
    el: Xml<'_, '_>,
    nodes: &mut HashMap<String, Control>,
    actions: &mut HashMap<(Element, EventKind), String>,
) {
    let tag = el.tag_name().name();
    let attrs = attrs_of(el);

    let control = match tag {
        "Div" => {
            let node = cx.create_child(parent, NodeData::Div);
            container_defaults(cx, node, "Div");
            Control::structural(node, attrs.clone(), Baseline::Div)
        }
        "Column" => {
            let column = Column::build(cx, parent, 0.0);
            container_defaults(cx, column.root, "Column");
            Control::structural(column.root, attrs.clone(), Baseline::Column)
        }
        "Row" => {
            let row = Row::build(cx, parent, 0.0);
            container_defaults(cx, row.root, "Row");
            Control::structural(row.root, attrs.clone(), Baseline::Row)
        }
        "Grid" => {
            let grid = Grid::build(cx, parent, &[]);
            container_defaults(cx, grid.root, "Grid");
            Control::structural(grid.root, attrs.clone(), Baseline::Grid)
        }
        "Center" => {
            let center = Center::build(cx, parent);
            container_defaults(cx, center.root, "Center");
            Control::structural(center.root, attrs.clone(), Baseline::Center)
        }
        "Scroll" => {
            let scroll = crate::widget::Scroll::build_auto(cx, parent);
            container_defaults(cx, scroll.root, "Scroll");
            Control::structural(scroll.root, attrs.clone(), Baseline::Scroll)
        }
        "Text" => {
            let font = attr(&attrs, "font").map(str::to_owned);
            Control::new(Inner::Text(text_control(cx, parent, el, &attrs)), attrs.clone())
                .with_baseline(Baseline::Text { font })
        }
        "Button" => Control::new(Inner::Button(button_control(cx, parent, el, &attrs)), attrs.clone()),
        "Tag" => {
            let text = inline_text(el, &attrs);
            let tone = attr(&attrs, "tone").map(tone_of).unwrap_or_default();
            Control::new(Inner::Tag(Tag::build(cx, parent, text.as_str(), tone)), attrs.clone())
        }
        "Badge" => {
            let count = attr(&attrs, "count").and_then(plain).map(|value| {
                value
                    .parse::<u32>()
                    .unwrap_or_else(|_| panic!("count=\"{value}\" 需要整数"))
            });
            Control::new(Inner::Badge(Badge::build(cx, parent, count)), attrs.clone())
        }
        "Avatar" => {
            let text = inline_text(el, &attrs);
            let size = f64_attr(&attrs, "size", 40.0);
            Control::new(Inner::Avatar(Avatar::build(cx, parent, &text, size)), attrs.clone())
        }
        "Link" => {
            let text = inline_text(el, &attrs);
            Control::new(Inner::Link(Link::build(cx, parent, &text)), attrs.clone())
        }
        "Loading" => {
            let message = inline_text(el, &attrs);
            Control::new(Inner::Loading(Loading::build(cx, parent, &message)), attrs.clone())
        }
        "Progress" => {
            let value = f64_attr(&attrs, "value", 0.0);
            Control::new(Inner::Progress(Progress::build(cx, parent, value)), attrs.clone())
        }
        "Statistic" => {
            let label = attr(&attrs, "label").and_then(plain).unwrap_or("");
            let value = attr(&attrs, "value").and_then(plain).unwrap_or("0");
            Control::new(
                Inner::Statistic(Statistic::build(cx, parent, label, value)),
                attrs.clone(),
            )
        }
        "Divider" => {
            let divider = Divider::build(cx, parent);
            Control::structural(divider.root, attrs.clone(), Baseline::Divider)
        }
        "Icon" => {
            let name = attr(&attrs, "name").unwrap_or_else(|| panic!("<Icon> 需要 name 属性"));
            let icon = icon_of(name);
            let size = f64_attr(&attrs, "size", icon.default_size());
            let node = cx.create_child(parent, NodeData::Icon { icon, size });
            Control::new(Inner::Node(node), attrs.clone())
        }
        "Input" => {
            let placeholder = attr(&attrs, "placeholder").and_then(plain).unwrap_or("");
            let field = Input::build(cx, parent, placeholder);
            // 初值必须走原语写值：`NodeData::TextInput.initial` 只是种子，不产生失效。
            if let Some(value) = attr(&attrs, "value").and_then(plain) {
                field.set_value(cx, value);
            }
            if bool_attr(&attrs, "secure").unwrap_or(false) {
                field.set_secure(cx, true);
            }
            Control::new(Inner::Input(field), attrs.clone())
        }
        "InputNumber" => {
            let value = f64_attr(&attrs, "value", 0.0);
            let min = f64_attr(&attrs, "min", 0.0);
            let max = f64_attr(&attrs, "max", 100.0);
            let step = f64_attr(&attrs, "step", 1.0);
            Control::new(
                Inner::InputNumber(InputNumber::build(cx, parent, value, min, max, step)),
                attrs.clone(),
            )
        }
        "Switch" => {
            let on = bool_attr(&attrs, "on").unwrap_or(false);
            Control::new(Inner::Switch(Switch::build(cx, parent, on)), attrs.clone())
        }
        "Checkbox" => {
            let label = attr(&attrs, "label").and_then(plain).unwrap_or("");
            let checked = bool_attr(&attrs, "checked").unwrap_or(false);
            Control::new(
                Inner::Checkbox(Checkbox::build(cx, parent, label, checked)),
                attrs.clone(),
            )
        }
        "Slider" => {
            let min = f64_attr(&attrs, "min", 0.0);
            let max = f64_attr(&attrs, "max", 100.0);
            let value = f64_attr(&attrs, "value", min);
            Control::new(Inner::Slider(Slider::build(cx, parent, min, max, value)), attrs.clone())
        }
        "Select" => {
            let labels = item_list(&attrs);
            let selected = attr(&attrs, "selected").and_then(plain).map(|value| {
                value
                    .parse::<usize>()
                    .unwrap_or_else(|_| panic!("selected=\"{value}\" 需要下标"))
            });
            Control::new(
                Inner::Select(Select::build(cx, parent, &labels, selected)),
                attrs.clone(),
            )
        }
        "Tabs" => {
            let labels = item_list(&attrs);
            let selected = attr(&attrs, "selected")
                .and_then(plain)
                .map(|value| {
                    value
                        .parse::<usize>()
                        .unwrap_or_else(|_| panic!("selected=\"{value}\" 需要下标"))
                })
                .unwrap_or(0);
            Control::new(
                Inner::Tabs(Tabs::build(cx, parent, &labels, selected, TabsTheme::Normal)),
                attrs.clone(),
            )
        }
        "Alert" => {
            let kind = match attr(&attrs, "kind").unwrap_or("info") {
                "info" => AlertTheme::Info,
                "success" => AlertTheme::Success,
                "warning" => AlertTheme::Warning,
                "error" => AlertTheme::Error,
                other => panic!("Alert kind=\"{other}\" 非法（info/success/warning/error）"),
            };
            let message = inline_text(el, &attrs);
            Control::new(Inner::Alert(Alert::build(cx, parent, kind, &message)), attrs.clone())
        }
        "Card" => {
            let title = attr(&attrs, "title").and_then(plain).unwrap_or("");
            Control::new(Inner::Card(Card::build(cx, parent, title)), attrs.clone())
        }
        "Collapse" => {
            let title = attr(&attrs, "title").and_then(plain).unwrap_or("");
            let expanded = bool_attr(&attrs, "expanded").unwrap_or(false);
            Control::new(
                Inner::Collapse(Collapse::build(cx, parent, title, expanded)),
                attrs.clone(),
            )
        }
        "Empty" => {
            let text = inline_text(el, &attrs);
            Control::new(Inner::Empty(Empty::build(cx, parent, &text)), attrs.clone())
        }
        "List" => {
            let items = item_list(&attrs);
            let selected = usize_attr(&attrs, "selected");
            Control::new(Inner::List(List::build(cx, parent, &items, selected)), attrs.clone())
        }
        "RadioGroup" => {
            let options = item_list(&attrs);
            let selected = usize_attr(&attrs, "selected").unwrap_or(0);
            Control::new(
                Inner::RadioGroup(RadioGroup::build(cx, parent, &options, selected)),
                attrs.clone(),
            )
        }
        "Steps" => {
            let items = item_list(&attrs);
            let current = usize_attr(&attrs, "current").unwrap_or(0);
            Control::new(Inner::Steps(Steps::build(cx, parent, &items, current)), attrs.clone())
        }
        "Pagination" => {
            let total = usize_attr(&attrs, "total").unwrap_or(1).max(1);
            let pagination = Pagination::build(cx, parent, total);
            let page = usize_attr(&attrs, "page").unwrap_or(1).max(1);
            pagination.set_page(cx, page);
            Control::new(Inner::Pagination(pagination), attrs.clone()).with_page(page)
        }
        "Breadcrumb" => {
            let items = item_list(&attrs);
            Control::new(Inner::Breadcrumb(Breadcrumb::build(cx, parent, &items)), attrs.clone())
        }
        "Drawer" => {
            let side = match attr(&attrs, "side").and_then(plain) {
                Some("left") => DrawerSide::Left,
                Some("top") => DrawerSide::Top,
                Some("bottom") => DrawerSide::Bottom,
                _ => DrawerSide::Right,
            };
            Control::new(Inner::Drawer(Drawer::build(cx, parent, side)), attrs.clone())
        }
        "TagInput" => Control::new(Inner::TagInput(TagInput::build(cx, parent)), attrs.clone()),
        "TreeSelect" => {
            // MVP：TreeNode 从 `nodes` attr 硬编码，默认两个分支。
            let default_nodes = vec![
                TreeNode::branch(1, "项目 A", vec![TreeNode::leaf(2, "任务 1")]),
                TreeNode::leaf(3, "项目 B"),
            ];
            Control::new(
                Inner::TreeSelect(TreeSelect::build(cx, parent, default_nodes)),
                attrs.clone(),
            )
        }
        "Table" => {
            // MVP：硬编码 Demo 数据，VM 绑定后续扩展。
            let cols = vec![
                TableColumn {
                    key: "name".into(),
                    title: "名称".into(),
                    width: 120.0,
                },
                TableColumn {
                    key: "value".into(),
                    title: "值".into(),
                    width: 80.0,
                },
            ];
            let rows = vec![
                {
                    let mut m = std::collections::HashMap::new();
                    m.insert("name".to_owned(), "首项".to_owned());
                    m.insert("value".to_owned(), "1".to_owned());
                    m
                },
                {
                    let mut m = std::collections::HashMap::new();
                    m.insert("name".to_owned(), "次项".to_owned());
                    m.insert("value".to_owned(), "2".to_owned());
                    m
                },
            ];
            Control::new(Inner::Table(Table::build(cx, parent, cols, rows)), attrs.clone())
        }
        "if" => {
            let node = cx.create_child(parent, NodeData::Div);
            container_defaults(cx, node, "Div");
            Control::structural(node, attrs.clone(), Baseline::Div)
        }
        // 重复区：只建包装层。行由生成的绑定代码用 `build_in` 逐行建，
        // 模板子元素在这里**不**物化（否则每行都会多出一份）。
        "for" => {
            let node = cx.create_child(parent, NodeData::Div);
            container_defaults(cx, node, "Div");
            Control::structural(node, attrs.clone(), Baseline::Div)
        }
        other => match custom::build(cx, parent, other, &attrs) {
            Some(widget) => Control::custom(widget, attrs.clone()),
            None => {
                panic!("未知标签 <{other}>（v1 支持的标签见 docs/DESIGN.md §9.2；自定义标签需先 register_custom）")
            }
        },
    };

    let node = control.node();
    // 子节点挂到哪由控件决定（`Card` 挂到 body），在句柄被取走前算出来。
    let content = control.content_parent();
    // 自定义标签的根归属挂载进来的子实例，宿主不能直写它的样式（会走 tell）；
    // 样式属性已交给工厂，在控件自己的 `build` 里合并。
    if !control.is_custom() {
        style::apply(cx, node, &attrs);
        // 控件根节点的归属权在控件实例自己手里（例如 Button），宿主只能通过控件
        // 消息设置提示；这类控件已在构造函数里读 `tooltip`，这里只处理结构节点。
        if cx.owner_of(node) == Some(cx.widget_id()) {
            attach_tooltip(cx, node, &attrs);
        }
    }

    if let Some(id) = attr(&attrs, "id") {
        if nodes.contains_key(id) {
            panic!("XML 里 id=\"{id}\" 重复");
        }
        nodes.insert(id.to_owned(), control);
    }

    // 事件声明：`on-click` / `on-change` 记到动作表，由宿主用 `Built::action_of` 取回。
    for (attribute, kind) in [("on-click", EventKind::Click), ("on-change", EventKind::Change)] {
        if let Some(name) = attr(&attrs, attribute) {
            actions.insert((node, kind), name.to_owned());
        }
    }

    // 容器继续建子节点；`for` 的模板由 `build_in` 逐行建，这里必须跳过，
    // 否则每行都会多出一份（而且外层这次建出来的没人认领）。
    if is_container(tag) && tag != "for" {
        for child in el.children().filter(Xml::is_element) {
            if is_deferred(child.tag_name().name()) {
                continue;
            }
            element(cx, content, child, nodes, actions);
        }
    } else if tag != "for" && !is_deferred(tag) && el.children().any(|child| Xml::is_element(&child)) {
        panic!("<{tag}> 是叶子标签，不能承载子元素");
    }
}

/// 不在主树里物化的标签：`<Dialog>` 由生成的代码在打开时建到浮层根下。
fn is_deferred(tag: &str) -> bool {
    matches!(tag, "Dialog" | "Window")
}

/// 可以承载子节点的标签（其余是叶子控件）。
fn is_container(tag: &str) -> bool {
    matches!(
        tag,
        "Div" | "Column" | "Row" | "Grid" | "Center" | "Scroll" | "Card" | "Collapse" | "Drawer" | "if" | "for"
    )
}

// ---- 控件构造 ----

fn text_control(cx: &mut Ctx<'_>, parent: Element, el: Xml<'_, '_>, attrs: &[(String, String)]) -> Text {
    let content = attr(attrs, "text")
        .and_then(plain)
        .map(str::to_owned)
        .unwrap_or_else(|| el.text().unwrap_or("").to_owned());
    let font = font_spec(cx.theme(), attr(attrs, "font"));
    Text::build(cx, parent, content, font)
}

fn button_control(cx: &mut Ctx<'_>, parent: Element, el: Xml<'_, '_>, attrs: &[(String, String)]) -> Button {
    let label = inline_text(el, attrs);
    let button = Button::build(cx, parent, label);
    if let Some(variant) = attr(attrs, "variant") {
        button.set_variant(cx, button_variant(variant));
    }
    if let Some(icon) = attr(attrs, "icon") {
        button.set_icon(cx, icon_of(icon));
    }
    if let Some(tooltip) = attr(attrs, "tooltip") {
        button.set_tooltip(cx, Some(Arc::from(tooltip)));
    }
    if let Some(disabled) = bool_attr(attrs, "disabled") {
        button.set_disabled(cx, disabled);
    }
    button
}

pub(crate) fn container_defaults(cx: &mut Ctx<'_>, node: Element, tag: &str) {
    let Some(current) = cx.node(node).map(|n| Style {
        layout: *n.layout_style(),
        visual: n.visual().clone(),
    }) else {
        return;
    };
    let mut style = current;
    match tag {
        // 纵向容器默认 `align-items: stretch`（与 CSS 的 `normal` 一致）：
        // 窗口拉宽时子项跟着填满，否则每个子节点都停在自身内容宽度上。
        "Div" | "Column" => {
            style.layout.direction = FlexDirection::Column;
            style.layout.align_items = AlignItems::Stretch;
            if tag == "Column" {
                style.visual.background = cx.theme().bg(BgToken::Container);
            }
        }
        "Row" => {
            style.layout.direction = FlexDirection::Row;
            style.layout.align_items = AlignItems::Center;
        }
        "Grid" => {
            style.layout.display = Display::Grid;
            style.layout.align_items = AlignItems::Stretch;
            style.visual.background = cx.theme().bg(BgToken::Container);
        }
        "Center" => {
            style.layout.direction = FlexDirection::Column;
            style.layout.align_items = AlignItems::Center;
            style.layout.justify_content = JustifyContent::Center;
        }
        "Scroll" => {
            style.layout.align_items = AlignItems::Stretch;
            style.visual.background = cx.theme().bg(BgToken::SpecialComponent);
        }
        _ => {}
    }
    cx.set_layout(node, style.layout);
    cx.set_visual(node, style.visual);
}

// ---- 属性取值 ----

fn attrs_of(el: Xml<'_, '_>) -> Vec<(String, String)> {
    el.attributes()
        .map(|attribute| (attribute.name().to_owned(), attribute.value().to_owned()))
        .collect()
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// 字面量：`{field}` 是绑定占位，构造期按"空"处理，真实值由 `apply_all` 写入。
fn plain(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('{') && trimmed.ends_with('}') {
        None
    } else {
        Some(trimmed)
    }
}

fn inline_text(el: Xml<'_, '_>, attrs: &[(String, String)]) -> String {
    attr(attrs, "label")
        .or_else(|| attr(attrs, "text"))
        .and_then(plain)
        .map(str::to_owned)
        .unwrap_or_else(|| el.text().unwrap_or("").to_owned())
}

fn f64_attr(attrs: &[(String, String)], name: &str, default: f64) -> f64 {
    attr(attrs, name)
        .and_then(plain)
        .map(|value| {
            value
                .parse::<f64>()
                .unwrap_or_else(|_| panic!("属性 {name}=\"{value}\" 需要数字"))
        })
        .unwrap_or(default)
}

fn usize_attr(attrs: &[(String, String)], name: &str) -> Option<usize> {
    attr(attrs, name).and_then(plain).map(|value| {
        value
            .parse::<usize>()
            .unwrap_or_else(|_| panic!("属性 {name}=\"{value}\" 需要非负整数"))
    })
}

fn bool_attr(attrs: &[(String, String)], name: &str) -> Option<bool> {
    attr(attrs, name).and_then(plain).map(|value| match value {
        "true" => true,
        "false" => false,
        _ => panic!("属性 {name}=\"{value}\" 只支持 true / false"),
    })
}

fn item_list(attrs: &[(String, String)]) -> Vec<&str> {
    // `List` / `Tabs` / `Select` 用 `items`，`RadioGroup` 用 `options`。
    attr(attrs, "items")
        .or_else(|| attr(attrs, "options"))
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn tone_of(value: &str) -> ControlTone {
    match value {
        "default" => ControlTone::Default,
        "primary" => ControlTone::Primary,
        "danger" => ControlTone::Danger,
        "success" => ControlTone::Success,
        "warning" => ControlTone::Warning,
        _ => panic!("tone=\"{value}\" 非法"),
    }
}

fn button_variant(value: &str) -> ButtonVariant {
    match value {
        "base" => ButtonVariant::Base,
        "outline" => ButtonVariant::Outline,
        "dashed" => ButtonVariant::Dashed,
        "text" => ButtonVariant::Text,
        "icon" => ButtonVariant::Icon,
        _ => panic!("variant=\"{value}\" 非法"),
    }
}

fn icon_of(value: &str) -> Icon {
    match value {
        "check" => Icon::Check,
        "chevron-down" => Icon::ChevronDown,
        "check-circle" => Icon::CheckCircle,
        "info-circle" => Icon::InfoCircle,
        "warning-circle" => Icon::WarningCircle,
        "error-circle" => Icon::ErrorCircle,
        "close" => Icon::Close,
        "star" => Icon::Star,
        "chevron-left" => Icon::ChevronLeft,
        "chevron-right" => Icon::ChevronRight,
        "plus" => Icon::Plus,
        "minus" => Icon::Minus,
        "spinner" => Icon::Spinner,
        "poweroff" => Icon::Poweroff,
        "clear" => Icon::Clear,
        "menu" => Icon::Menu,
        "folder" => Icon::Folder,
        "send" => Icon::Send,
        "terminal" => Icon::Terminal,
        _ => Icon::from_tdesign_name(value).unwrap_or_else(|| panic!("未知图标 \"{value}\"")),
    }
}

fn font_spec(theme: &UiTheme, name: Option<&str>) -> FontSpec {
    let style = match name {
        Some(value) => {
            let Some(token) = value.strip_prefix('@') else {
                panic!("font=\"{value}\" 需要 @<token> 形式（例如 @font-title-large）")
            };
            match style::token_value(theme, token) {
                TokenValue::Text(text) => text,
                other => panic!("font=\"{value}\" 需要字体 token，实际是 {other:?}"),
            }
        }
        None => theme.font(FontToken::BodyMedium),
    };
    FontSpec {
        size: style.size,
        weight: style.weight,
        line_height: Some(style.line_height),
        ..FontSpec::default()
    }
}

/// 对话框浮层的声明：居中、按内容定尺寸、遮罩与关闭策略可选。
///
/// 关闭策略由调用方决定（Esc / 点外部），框架只负责拦，交互语义由 `on-dismiss` 承接。
#[must_use]
pub fn dialog_spec(cx: &Ctx<'_>, mask: bool, escape: bool, outside: bool) -> OverlaySpec {
    let dismiss = match (escape, outside) {
        (true, true) => DismissPolicy::All,
        (true, false) => DismissPolicy::Escape,
        (false, true) => DismissPolicy::Outside,
        (false, false) => DismissPolicy::None,
    };
    let spec = OverlaySpec::centered().fit_content().dismiss(dismiss);
    if mask {
        spec.mask(cx.theme().misc(MiscToken::MaskActive))
    } else {
        spec
    }
}

fn attach_tooltip(cx: &mut Ctx<'_>, node: Element, attrs: &[(String, String)]) {
    if let Some(text) = attr(attrs, "tooltip").and_then(plain) {
        cx.set_tooltip(node, Some(text.into()));
    }
}

fn scrollbar(theme: &UiTheme) -> ScrollbarDecl {
    ScrollbarDecl {
        width: 8.0,
        track_color: Some(theme.misc(MiscToken::ScrollTrack)),
        thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
        visibility: ScrollbarVisibility::Auto,
    }
}

/// 按当前主题重算结构节点的基线（容器布局 / 背景 / 滚动条 / 默认字体）。
///
/// 这是结构节点的「`sync` 基线」：它们没有 `Widget` 对象，主题切换只能由这里重写。
/// 先基线、后 XML 重放（调用方负责顺序），保持「XML 覆盖值 > 主题默认值」。
pub(crate) fn rebase(cx: &mut Ctx<'_>, node: Element, baseline: &Baseline) {
    // 控件实例拥有的根节点由控件自己的 `sync` 重建基线；markup 只负责重放覆盖样式。
    if cx.owner_of(node).is_some_and(|owner| owner != cx.widget_id()) {
        return;
    }
    match baseline {
        Baseline::None => {}
        Baseline::Div | Baseline::Column | Baseline::Row | Baseline::Grid | Baseline::Center => {
            let tag = match baseline {
                Baseline::Column => "Column",
                Baseline::Row => "Row",
                Baseline::Grid => "Grid",
                Baseline::Center => "Center",
                _ => "Div",
            };
            container_defaults(cx, node, tag);
        }
        Baseline::Scroll => {
            container_defaults(cx, node, "Scroll");
            let theme = cx.theme_shared();
            let Some((axis, _)) = cx.node(node).and_then(|current| current.data().scroll()) else {
                return;
            };
            cx.set_data(
                node,
                NodeData::Scroll {
                    axis,
                    scrollbar: scrollbar(&theme),
                },
            );
        }
        Baseline::Divider => {
            let theme = cx.theme_shared();
            let Some(mut style) = cx.node(node).map(|current| Style {
                layout: *current.layout_style(),
                visual: current.visual().clone(),
            }) else {
                return;
            };
            style.visual.background = theme.border(BorderToken::Level1);
            {
                let parts = style;
                cx.set_layout(node, parts.layout);
                cx.set_visual(node, parts.visual);
            }
        }
        Baseline::Text { font } => {
            let theme = cx.theme_shared();
            let font = font_spec(&theme, font.as_deref());
            let content = cx
                .node(node)
                .and_then(|current| current.data().text().map(|(content, _)| Arc::clone(content)));
            if let Some(content) = content {
                cx.set_data(node, NodeData::Text { content, font });
            }
            let Some(mut style) = cx.node(node).map(|current| Style {
                layout: *current.layout_style(),
                visual: current.visual().clone(),
            }) else {
                return;
            };
            style.visual.color = theme.text(TextToken::Primary);
            style.visual.inherit_color = true;
            style.visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            {
                let parts = style;
                cx.set_layout(node, parts.layout);
                cx.set_visual(node, parts.visual);
            }
        }
    }
}
