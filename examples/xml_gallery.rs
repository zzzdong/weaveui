//! 全控件画廊（XML 版）：视图在 `xml_gallery.xml`，业务只有数据与命令。
//!
//! 与 `gallery.rs` 对照：纯代码版手写 `build` / `command`，这里由
//! `#[view_model(..., ui)]` 代劳；markup 未接入的控件在纯代码版里演示。
//!
//! 运行：`cargo run --example xml_gallery --features markup`（需要图形环境）。

use std::error::Error;

use weaveui::view_model;
use weaveui::window::run_app;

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
    rows: Vec<GalleryRow>,
}

impl GalleryVmCommands for GalleryVm {
    fn say_hello(&mut self) {
        self.set_status("Button：已点击");
    }

    fn rename(&mut self, value: &str) {
        self.set_name(value);
        self.set_status(format!("TextField：{value}"));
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
    run_app(GalleryVmApp::new(initial_vm()))?;
    Ok(())
}
