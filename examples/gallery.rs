//! 全控件画廊（纯代码版）：一个 `Component` 建出所有公开控件。
//!
//! 每个控件按分区摆在卡片里，离散操作同时更新状态栏并弹一条 Message；
//! 数据处理与 XML 版保持一致，方便对照
//! `xml_gallery.rs` / `xml_gallery.xml`。
//!
//! 运行：`cargo run --example gallery`（需要图形环境）。

use std::any::Any;
use std::error::Error;

use weaveui::dom::{
    Element, FlexDirection, FlexWrap, FontSpec, GridTrackSize, Icon, Length, NodeData, RawCommand, WidgetId,
};
use weaveui::geom::{Edges, Size};
use weaveui::platform::{WindowOptions, run};
use weaveui::runtime::Runtime;
use weaveui::widget::{
    Alert, AlertTheme, Avatar, Badge, Breadcrumb, Button, Card, Center, Checkbox, Collapse, Column, Component,
    ControlTone, Ctx, Dialog, Divider, Drawer, DrawerSide, Empty, Grid, Input, InputNumber, Link, LinkAction, List,
    Loading, MenuBar, MenuBarAction, MenuItem, MenuItemAction, MessageHost, Pagination, Progress, RadioGroup, Row,
    Scroll, Select, Slider, Space, Statistic, Steps, Switch, Table, TableColumn, Tabs, TabsTheme, Tag, TagInput, Text,
    Tree, TreeAction, TreeNode, TreeSelect, VirtualList, VirtualListAction,
};

const ITEMS: [&str; 4] = ["甲", "乙", "丙", "丁"];
const STEPS: [&str; 3] = ["开始", "进行", "完成"];
const CRUMBS: [&str; 3] = ["首页", "列表", "详情"];

fn section(cx: &mut Ctx<'_>, parent: Element, title: &str) -> Element {
    let card = Card::build(cx, parent, title);
    cx.edit_layout(card.body, |layout| layout.gap = Size::new(12.0, 12.0));
    card.body
}

fn row(cx: &mut Ctx<'_>, parent: Element) -> Element {
    let line = Row::build(cx, parent, 0.0).with_gap(cx, 12.0).root;
    cx.edit_layout(line, |layout| layout.wrap = FlexWrap::Wrap);
    line
}

#[derive(Default)]
struct Gallery {
    root: Element,
    status: Element,
    button: Option<Button>,
    outline_button: Option<Button>,
    link: Option<Link>,
    progress: Option<Progress>,
    slider: Option<Slider>,
    check: Option<Checkbox>,
    checked: bool,
    switch: Option<Switch>,
    switched: bool,
    number: Option<InputNumber>,
    tabs: Option<Tabs>,
    select: Option<Select>,
    list: Option<List>,
    radio: Option<RadioGroup>,
    pagination: Option<Pagination>,
    page: usize,
    toast_button: Option<Button>,
    /// 统一管理同屏多条消息（宿主内部负责堆叠与回收）。
    messages: Option<MessageHost>,
    dialog_button: Option<Button>,
    dialog: Option<Dialog>,
    dialog_close: Option<Button>,
    drawer_button: Option<Button>,
    drawer: Option<Drawer>,
    tree_select: Option<TreeSelect>,
    table: Option<Table>,
}

impl Gallery {
    fn report(&self, cx: &mut Ctx<'_>, message: impl AsRef<str>) {
        cx.set_text(self.status, message.as_ref());
    }

    /// 离散操作同时更新状态栏并弹一条 Message；多条同时存在时纵向堆叠。
    fn notify(&mut self, cx: &mut Ctx<'_>, message: impl AsRef<str>) {
        let message = message.as_ref();
        self.report(cx, message);
        if let Some(messages) = &self.messages {
            messages.show(cx, message, 2.0);
        }
    }
}

impl Component for Gallery {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.div();
        cx.edit_layout(self.root, |layout| {
            layout.width = Length::px(940.0);
            layout.height = Length::px(880.0);
        });
        self.messages = Some(MessageHost::build(cx, self.root));

        let scroll = Scroll::build(cx, self.root, 920.0, 860.0);
        let content = scroll.root;
        cx.edit_layout(content, |layout| {
            layout.padding = Edges::all(16.0);
            layout.gap = Size::new(14.0, 14.0);
        });

        Text::build(
            cx,
            content,
            "weaveui 全控件画廊 · 纯代码",
            FontSpec {
                size: 20.0,
                weight: 600,
                ..FontSpec::default()
            },
        );
        self.status = Text::build(cx, content, "点击控件查看反馈", FontSpec::default()).root;
        Divider::build(cx, content);

        // 文本 / 展示
        let group = section(cx, content, "文本与展示");
        let line = row(cx, group);
        Text::build(cx, line, "Text", FontSpec::default());
        self.button = Some(Button::build(cx, line, "Button（点我）"));
        self.outline_button = Some(cx.button(line, "次级按钮"));
        self.outline_button
            .as_ref()
            .unwrap()
            .set_variant(cx, weaveui::widget::ButtonVariant::Outline);
        self.link = Some(Link::build(cx, line, "Link（点我）"));
        let line = row(cx, group);
        Tag::build(cx, line, "Tag", ControlTone::Primary);
        Badge::build(cx, line, Some(12));
        Avatar::build(cx, line, "李", 36.0);
        Loading::build(cx, line, "加载中");
        Statistic::build(cx, line, "访问量", "1,024");
        cx.create_child(
            line,
            NodeData::Icon {
                icon: Icon::Star,
                size: 20.0,
            },
        );

        // 反馈
        let group = section(cx, content, "反馈与空态");
        let line = row(cx, group);
        Alert::build(cx, line, AlertTheme::Info, "信息提示");
        Alert::build(cx, line, AlertTheme::Success, "成功提示");
        let line = row(cx, group);
        Alert::build(cx, line, AlertTheme::Warning, "警告提示");
        Alert::build(cx, line, AlertTheme::Error, "错误提示");
        let line = row(cx, group);
        self.progress = Some(Progress::build(cx, line, 0.25));
        self.toast_button = Some(Button::build(cx, line, "弹一条 Message"));
        Empty::build(cx, line, "暂无数据");

        // 表单
        let group = section(cx, content, "表单");
        let line = row(cx, group);
        Input::build(cx, line, "请输入文本");
        self.number = Some(InputNumber::build(cx, line, 3.0, 0.0, 10.0, 1.0));
        let line = row(cx, group);
        self.slider = Some(Slider::build(cx, line, 0.0, 100.0, 25.0));
        self.checked = true;
        self.check = Some(Checkbox::build(cx, line, "Checkbox", self.checked));
        self.switch = Some(Switch::build(cx, line, true));
        self.switched = true;

        // 选择与导航
        let group = section(cx, content, "选择与导航");
        let line = row(cx, group);
        self.tabs = Some(Tabs::build(cx, line, &STEPS, 0, TabsTheme::Normal));
        self.select = Some(Select::build(cx, line, &ITEMS, Some(0)));
        let line = row(cx, group);
        self.list = Some(List::build(cx, line, &ITEMS, Some(0)));
        self.radio = Some(RadioGroup::build(cx, line, &ITEMS, 0));
        let line = row(cx, group);
        Steps::build(cx, line, &STEPS, 1);
        Breadcrumb::build(cx, line, &CRUMBS);
        self.page = 1;
        self.pagination = Some(Pagination::build(cx, line, 5));
        let line = row(cx, group);
        MenuBar::build(
            cx,
            line,
            32.0,
            &[("文件", &["新建", "打开"]), ("编辑", &["复制", "粘贴"])],
        );
        MenuItem::build(cx, line, "更多操作", &["重命名", "删除"]);

        // 数据与容器
        let group = section(cx, content, "数据与容器");
        let line = row(cx, group);
        Card::build(cx, line, "Card");
        let collapse = Collapse::build(cx, line, "Collapse（点标题）", false);
        Text::build(cx, collapse.content, "折叠内容", FontSpec::default());
        let grid = Grid::build(cx, line, &[GridTrackSize::Px(80.0), GridTrackSize::Fr(1.0)]);
        Text::build(cx, grid.root, "Grid", FontSpec::default());
        Text::build(cx, grid.root, "两列", FontSpec::default());
        let line = row(cx, group);
        let space = Space::build(cx, line, FlexDirection::Row, 8.0);
        Text::build(cx, space.root, "Space", FontSpec::default());
        Text::build(cx, space.root, "间隔", FontSpec::default());
        let center = Center::build(cx, line);
        Text::build(cx, center.root, "Center", FontSpec::default());
        let column = Column::build(cx, line, 4.0);
        Text::build(cx, column.root, "Column", FontSpec::default());
        Text::build(cx, column.root, "纵向", FontSpec::default());

        let line = row(cx, group);
        VirtualList::build(cx, line, &["虚拟行 1", "虚拟行 2", "虚拟行 3", "虚拟行 4"], 28.0, 112.0);
        Tree::build(
            cx,
            line,
            vec![
                TreeNode::branch(
                    1,
                    "根目录",
                    vec![TreeNode::leaf(2, "子项 A"), TreeNode::leaf(3, "子项 B")],
                ),
                TreeNode::leaf(4, "另一个节点"),
            ],
        );

        // 浮层控件：Dialog 的内容常驻，点击按钮时搬到浮层。
        let group = section(cx, content, "浮层");
        let line = row(cx, group);
        self.dialog_button = Some(Button::build(cx, line, "打开 Dialog"));
        let dialog = Dialog::build(cx, line, "Dialog");
        Text::build(cx, dialog.body, "这是一个对话框的正文。", FontSpec::default());
        self.dialog_close = Some(Button::build(cx, dialog.footer, "关闭"));
        self.dialog = Some(dialog);

        self.drawer_button = Some(Button::build(cx, line, "打开 Drawer（右）"));
        let drawer = Drawer::build(cx, line, DrawerSide::Right);
        Text::build(cx, drawer.panel, "这是 Drawer 的内容。", FontSpec::default());
        self.drawer = Some(drawer);

        // 选择扩展
        let group = section(cx, content, "选择扩展");
        let line = row(cx, group);
        self.tree_select = Some(TreeSelect::build(
            cx,
            line,
            vec![
                TreeNode::branch(
                    1,
                    "项目 A",
                    vec![TreeNode::leaf(2, "任务 1"), TreeNode::leaf(3, "任务 2")],
                ),
                TreeNode::leaf(4, "项目 B"),
            ],
        ));
        TagInput::build(cx, line);

        // 数据展示
        let group = section(cx, content, "数据展示");
        let line = row(cx, group);
        self.table = Some(Table::build(
            cx,
            line,
            vec![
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
            ],
            vec![
                {
                    let mut m = std::collections::HashMap::new();
                    m.insert("name".into(), "首项".into());
                    m.insert("value".into(), "1".into());
                    m
                },
                {
                    let mut m = std::collections::HashMap::new();
                    m.insert("name".into(), "次项".into());
                    m.insert("value".into(), "2".into());
                    m
                },
                {
                    let mut m = std::collections::HashMap::new();
                    m.insert("name".into(), "尾项".into());
                    m.insert("value".into(), "3".into());
                    m
                },
            ],
        ));

        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } => {
                if self.toast_button.as_ref().is_some_and(|button| *key == button.root) {
                    self.notify(cx, "Message：操作已完成");
                    return true;
                }
                if self.button.as_ref().is_some_and(|button| *key == button.root) {
                    self.notify(cx, "Button：已点击");
                    return true;
                }
                if self.outline_button.as_ref().is_some_and(|button| *key == button.root) {
                    self.notify(cx, "次级 Button：已点击");
                    return true;
                }
                if self.link.as_ref().is_some_and(|link| *key == link.root) {
                    self.notify(cx, "Link：已点击");
                    return true;
                }
                if self.dialog_button.as_ref().is_some_and(|button| *key == button.root) {
                    if let Some(dialog) = &self.dialog {
                        dialog.open(cx);
                    }
                    return true;
                }
                if self.dialog_close.as_ref().is_some_and(|button| *key == button.root) {
                    if let Some(dialog) = &self.dialog {
                        dialog.close(cx);
                    }
                    return true;
                }
                if self.drawer_button.as_ref().is_some_and(|button| *key == button.root) {
                    if let Some(drawer) = &self.drawer {
                        drawer.open(cx);
                    }
                    return true;
                }
                if let Some(slider) = &self.slider
                    && *key == slider.root
                {
                    // 拖动过程由 SliderChanged 处理；这里不重复消费点击。
                    return false;
                }
                if let Some(check) = &self.check
                    && *key == check.root
                {
                    self.checked = !self.checked;
                    check.set_checked(cx, self.checked);
                    self.notify(cx, format!("Checkbox：{}", self.checked));
                    return true;
                }
                if let Some(switch) = &self.switch
                    && *key == switch.root
                {
                    self.switched = !self.switched;
                    switch.set_on(cx, self.switched);
                    self.notify(cx, format!("Switch：{}", self.switched));
                    return true;
                }
                if let Some(number) = &mut self.number {
                    if number.is_inc(*key) {
                        number.step(cx, 1.0);
                        self.notify(cx, "InputNumber：+1");
                        return true;
                    }
                    if number.is_dec(*key) {
                        number.step(cx, -1.0);
                        self.notify(cx, "InputNumber：−1");
                        return true;
                    }
                }
                if let Some(tabs) = &self.tabs
                    && let Some(index) = tabs.index_of(*key)
                {
                    tabs.select(cx, index);
                    self.notify(cx, format!("Tabs：{}", STEPS[index]));
                    return true;
                }
                if let Some(select) = &self.select
                    && let Some(index) = select.option_at(*key)
                {
                    select.select(cx, index);
                    self.notify(cx, format!("Select：{}", ITEMS[index]));
                    return true;
                }
                if let Some(list) = &self.list
                    && let Some(index) = list.index_of(*key)
                {
                    list.select(cx, Some(index));
                    self.notify(cx, format!("List：{}", ITEMS[index]));
                    return true;
                }
                if let Some(radio) = &self.radio
                    && let Some(index) = radio.index_of(*key)
                {
                    radio.select(cx, index);
                    self.notify(cx, format!("RadioGroup：{}", ITEMS[index]));
                    return true;
                }
                if let Some(pagination) = &self.pagination
                    && let Some(index) = pagination.index_of(*key, self.page)
                {
                    pagination.set_page(cx, index);
                    self.page = index;
                    self.notify(cx, format!("Pagination：第 {index} 页"));
                    return true;
                }
                false
            }
            RawCommand::SliderChanged { key, value, .. } => {
                if self.slider.as_ref().is_some_and(|slider| *key == slider.root) {
                    if let Some(progress) = &mut self.progress {
                        progress.set_value(cx, value / 100.0);
                    }
                    self.report(cx, format!("Slider：{value:.0}"));
                    return true;
                }
                false
            }
            RawCommand::TextChanged { value, .. } => {
                if let Some(number) = &mut self.number
                    && number.is_input(command)
                {
                    number.commit(cx, value);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn on_child_action(&mut self, _from: WidgetId, action: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(LinkAction::Clicked(text)) = action.downcast_ref::<LinkAction>() {
            self.notify(cx, format!("Link：{text}"));
            return true;
        }
        if let Some(MenuBarAction::Selected { menu, item }) = action.downcast_ref::<MenuBarAction>() {
            self.notify(cx, format!("MenuBar：菜单 {menu} / 项 {item}"));
            return true;
        }
        if let Some(MenuItemAction::Selected(index)) = action.downcast_ref::<MenuItemAction>() {
            self.notify(cx, format!("MenuItem：第 {index} 项"));
            return true;
        }
        if let Some(TreeAction::Selected { id, .. }) | Some(TreeAction::Toggled(id)) =
            action.downcast_ref::<TreeAction>()
        {
            self.notify(cx, format!("Tree：节点 {id}"));
            return true;
        }
        if let Some(VirtualListAction::Selected(index)) = action.downcast_ref::<VirtualListAction>() {
            self.notify(cx, format!("VirtualList：第 {index} 行"));
            return true;
        }
        false
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    run(
        |runtime: &mut Runtime| {
            runtime.mount(Gallery::default());
        },
        WindowOptions::new("weaveui · Gallery(纯代码)").size(960, 900),
    )?;
    Ok(())
}
