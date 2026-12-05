//! 全控件画廊（XML 版）：视图在 `xml_gallery.xml`，业务只有数据与命令。
//!
//! 与 `gallery.rs` 对照：纯代码版手写 `build` / `command`，这里由
//! `#[view_model(..., ui)]` 代劳；markup 未接入的控件在纯代码版里演示。
//!
//! 运行：`cargo run --example xml_gallery --features markup`（需要图形环境）。

use std::collections::HashMap;
use std::error::Error;
use std::rc::Rc;

use weaveui::dom::{Display, Element, NodeData};
use weaveui::markup::{CustomWidget, register_custom};
use weaveui::view_model;
use weaveui::widget::{
    Ctx, Drawer, DrawerSide, Link, LinkAction, MessageHost, Table, TableColumn, TagInput, TreeSelect, TreeNode,
};
use weaveui::window::run_app;

/// `<Toast text="{status}"/>`：状态文案一变就弹一条 Message。
///
/// markup 没有内置 Message 标签，用自定义标签把「文本变化」翻译成
/// `Message::show`；这与纯代码版的 `notify()` 是同一条反馈路径。
struct ToastWidget {
    root: Element,
    last: String,
    messages: MessageHost,
}

impl ToastWidget {
    fn new(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let root = cx.create_child(parent, NodeData::Div);
        cx.edit_layout(root, |layout| layout.display = Display::None);
        let messages = MessageHost::build(cx, root);
        Self {
            root,
            last: String::new(),
            messages,
        }
    }
}

impl CustomWidget for ToastWidget {
    fn node(&self) -> Element {
        self.root
    }

    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        if value == self.last {
            return;
        }
        let first = self.last.is_empty();
        self.last = value.to_owned();
        if first {
            return;
        }
        self.messages.show(cx, value, 2.0);
    }
}

/// `<Drawer open="{show_drawer}" side="right">...</Drawer>`
struct DrawerWidget {
    root: Element,
    drawer: Drawer,
    open: bool,
}

impl DrawerWidget {
    fn new(cx: &mut Ctx<'_>, parent: Element, side_attr: Option<&str>) -> Self {
        let side = match side_attr {
            Some("left") => DrawerSide::Left,
            Some("top") => DrawerSide::Top,
            Some("bottom") => DrawerSide::Bottom,
            _ => DrawerSide::Right,
        };
        let drawer = Drawer::build(cx, parent, side);
        Self {
            root: drawer.root,
            drawer,
            open: false,
        }
    }
}

impl CustomWidget for DrawerWidget {
    fn node(&self) -> Element {
        self.root
    }
    fn content_parent(&self) -> Element {
        self.drawer.panel
    }
    fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        if value == self.open {
            return;
        }
        self.open = value;
        if value {
            self.drawer.open(cx);
        } else {
            self.drawer.close(cx);
        }
    }
}

/// `<TagInput/>` — 零参数，挂着就行。
struct TagInputWidget {
    root: Element,
}

impl TagInputWidget {
    fn new(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let tag = TagInput::build(cx, parent);
        Self { root: tag.root }
    }
}

impl CustomWidget for TagInputWidget {
    fn node(&self) -> Element {
        self.root
    }
}

/// `<TreeSelect selected="{selected_tree}"/>` — TreeNode 硬编码在工厂里。
struct TreeSelectWidget {
    root: Element,
}

impl TreeSelectWidget {
    fn new(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let tree = TreeSelect::build(
            cx,
            parent,
            vec![
                TreeNode::branch(1, "项目 A", vec![TreeNode::leaf(2, "任务 1"), TreeNode::leaf(3, "任务 2")]),
                TreeNode::leaf(4, "项目 B"),
            ],
        );
        Self { root: tree.root }
    }
}

impl CustomWidget for TreeSelectWidget {
    fn node(&self) -> Element {
        self.root
    }
}

/// `<Table/>` — Demo 版，columns/rows 硬编码。
struct TableWidget {
    root: Element,
}

impl TableWidget {
    fn new(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let mut row1 = HashMap::new();
        row1.insert("name".to_owned(), "首项".to_owned());
        row1.insert("value".to_owned(), "1".to_owned());
        let mut row2 = HashMap::new();
        row2.insert("name".to_owned(), "次项".to_owned());
        row2.insert("value".to_owned(), "2".to_owned());
        let table = Table::build(
            cx,
            parent,
            vec![
                TableColumn { key: "name".into(), title: "名称".into(), width: 120.0 },
                TableColumn { key: "value".into(), title: "值".into(), width: 80.0 },
            ],
            vec![row1, row2],
        );
        Self { root: table.root }
    }
}

impl CustomWidget for TableWidget {
    fn node(&self) -> Element {
        self.root
    }
}

/// `<for each="{rows}" key="id">` 的数据项。
#[derive(Debug, Default, Clone)]
struct GalleryRow {
    id: i64,
    name: String,
}

#[view_model(
    file = "examples/xml_gallery.xml",
    ui,
    title = "weaveui · Gallery（XML）",
    width = 960,
    height = 900
)]
#[derive(Default)]
struct GalleryVm {
    status: String,
    name: String,
    number: f64,
    volume: f64,
    checked: bool,
    switched: bool,
    selected_tab: usize,
    selected_option: usize,
    selected_row: usize,
    radio: usize,
    page: usize,
    current: usize,
    badge: f64,
    stat: String,
    show_detail: bool,
    confirm_open: bool,
    show_drawer: bool,
    rows: Vec<GalleryRow>,
}

impl GalleryVmCommands for GalleryVm {
    fn say_hello(&mut self) {
        self.set_status("Button：已点击");
    }

    fn rename(&mut self, value: &str) {
        self.set_name(value);
        self.set_status(format!("Input：{value}"));
    }

    fn change_number(&mut self, value: &str) {
        let value = value.parse::<f64>().unwrap_or(0.0);
        self.set_number(value);
        self.set_status(format!("InputNumber：{value:.0}"));
    }

    fn change_volume(&mut self, value: f64) {
        self.set_volume(value);
        self.set_status(format!("Slider / Progress：{value:.0}"));
    }

    fn toggle_check(&mut self) {
        let checked = !self.checked;
        self.set_checked(checked);
        self.set_status(format!("Checkbox：{checked}"));
    }

    fn toggle_switch(&mut self) {
        let switched = !self.switched;
        self.set_switched(switched);
        self.set_status(format!("Switch：{switched}"));
    }

    fn pick_tab(&mut self, index: usize) {
        self.set_selected_tab(index);
        self.set_status(format!("Tabs：第 {index} 项"));
    }

    fn pick_option(&mut self, index: usize) {
        self.set_selected_option(index);
        self.set_status(format!("Select：第 {index} 项"));
    }

    fn pick_row(&mut self, index: usize) {
        self.set_selected_row(index);
        self.set_status(format!("List：第 {index} 项"));
    }

    fn pick_radio(&mut self, index: usize) {
        self.set_radio(index);
        self.set_status(format!("RadioGroup：第 {index} 项"));
    }

    fn pick_page(&mut self, index: usize) {
        self.set_page(index);
        self.set_status(format!("Pagination：第 {index} 页"));
    }

    fn toggle_detail(&mut self) {
        let show = !self.show_detail;
        self.set_show_detail(show);
        self.set_status(format!("<if>：{show}"));
    }

    fn add_row(&mut self) {
        let id = self.rows.last().map_or(1, |row| row.id + 1);
        let mut rows = self.rows.clone();
        rows.push(GalleryRow {
            id,
            name: format!("第 {id} 行"),
        });
        self.set_rows(rows);
        self.set_status(format!("新增第 {id} 行"));
    }

    fn remove_row(&mut self, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        let mut rows = self.rows.clone();
        let row = rows.remove(index);
        self.set_rows(rows);
        self.set_status(format!("删除 {}", row.name));
    }

    fn open_confirm(&mut self) {
        self.set_confirm_open(true);
    }

    fn close_confirm(&mut self) {
        self.set_confirm_open(false);
    }

    fn open_drawer(&mut self) {
        self.set_show_drawer(true);
        self.set_status("Drawer：打开");
    }

    fn close_drawer(&mut self) {
        self.set_show_drawer(false);
        self.set_status("Drawer：关闭");
    }
}

fn initial_vm() -> GalleryVm {
    let mut vm = GalleryVm::default();
    vm.set_status("点击控件查看反馈");
    vm.set_number(3.0);
    vm.set_volume(25.0);
    vm.set_checked(true);
    vm.set_current(1);
    vm.set_badge(12.0);
    vm.set_stat("1,024".to_owned());
    vm.set_page(1);
    vm.set_rows(vec![
        GalleryRow {
            id: 1,
            name: "写 XML".to_owned(),
        },
        GalleryRow {
            id: 2,
            name: "绑 ViewModel".to_owned(),
        },
    ]);
    vm
}

fn main() -> Result<(), Box<dyn Error>> {
    register_custom("Toast", Rc::new(|cx, parent, _| Box::new(ToastWidget::new(cx, parent))));
    register_custom("Drawer", Rc::new(|cx, parent, attrs| {
        let side = attrs.iter().find(|(k, _)| k == "side").map(|(_, v)| v.as_str());
        Box::new(DrawerWidget::new(cx, parent, side))
    }));
    register_custom("TagInput", Rc::new(|cx, parent, _| Box::new(TagInputWidget::new(cx, parent))));
    register_custom("TreeSelect", Rc::new(|cx, parent, _| Box::new(TreeSelectWidget::new(cx, parent))));
    register_custom("Table", Rc::new(|cx, parent, _| Box::new(TableWidget::new(cx, parent))));
    run_app(GalleryVmApp::new(initial_vm()))?;
    weaveui::markup::unregister_custom("Toast");
    weaveui::markup::unregister_custom("Drawer");
    weaveui::markup::unregister_custom("TagInput");
    weaveui::markup::unregister_custom("TreeSelect");
    weaveui::markup::unregister_custom("Table");
    Ok(())
}
