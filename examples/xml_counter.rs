//! XML 描述 UI + ViewModel 绑定的端到端示例。
//!
//! `#[view_model(..., ui)]` 除了 View / setter / 命令 trait 之外，还生成一个
//! `CounterVmUi`：它持有 VM 与视图，把 `Component` 的全部样板（build / 事件 / 命令 /
//! 主题同步 / 每帧刷新）都代劳了。所以本示例只需要：
//!
//! 1. 一个结构体（数据）；
//! 2. `impl CounterVmCommands`（XML 里的动作）；
//! 3. `mount_widget(CounterVmUi::new(vm))`。
//!
//! 运行：`cargo run --example xml_counter --features markup`（需要图形环境）。

use std::error::Error;

use weaveui::view_model;
use weaveui::window::run_app;

/// 重复区的数据项：`key="id"` 指向这里的 `id`。
#[derive(Debug, Default)]
struct Todo {
    id: i64,
    title: String,
}

/// 子窗口：由父窗口的 `<Window vm="SettingsVm">` 打开，独立 VM + 独立 Runtime。
#[view_model(file = "examples/settings_window.xml", ui, title = "设置", width = 340, height = 220)]
#[derive(Default)]
struct SettingsVm {}

impl SettingsVmCommands for SettingsVm {}

/// 业务状态：字段变更由生成的 setter 记脏。
#[view_model(
    file = "examples/xml_counter.xml",
    ui,
    title = "weaveui · XML 计数器",
    width = 420,
    height = 520
)]
#[derive(Default)]
struct CounterVm {
    title: String,
    count: i64,
    name: String,
    running: bool,
    volume: f64,
    advanced: bool,
    todos: Vec<Todo>,
    ask_open: bool,
    show_settings: bool,
}

/// XML 里的 `on-click` / `on-change` 直接生成了这个 trait：一个命令一个方法，
/// 参数由控件决定（文本框给 `&str`、滑块给 `f64`、行给下标）。
impl CounterVmCommands for CounterVm {
    fn increment(&mut self) {
        self.count += 1;
    }

    fn reset(&mut self) {
        self.count = 0;
    }

    fn rename(&mut self, value: &str) {
        self.name = value.to_owned();
    }

    fn toggle(&mut self) {
        self.running = !self.running;
    }

    fn volume(&mut self, value: f64) {
        self.volume = value;
    }

    fn toggle_advanced(&mut self) {
        self.advanced = !self.advanced;
    }

    fn add_todo(&mut self) {
        let id = self.todos.last().map_or(1, |todo| todo.id + 1);
        self.todos.push(Todo {
            id,
            title: format!("第 {id} 项"),
        });
    }

    fn remove_todo(&mut self, index: usize) {
        if index < self.todos.len() {
            self.todos.remove(index);
        }
    }

    fn ask(&mut self) {
        self.ask_open = true;
    }

    fn dismiss(&mut self) {
        self.ask_open = false;
    }

    fn confirm_reset(&mut self) {
        self.count = 0;
        self.ask_open = false;
    }

    fn open_settings(&mut self) {
        self.show_settings = true;
    }

    fn close_settings(&mut self) {
        self.show_settings = false;
    }

    /// 用户点子窗口的 X：VM 收到通知，把 open 一起归位。
    fn settings_closed(&mut self) {
        self.show_settings = false;
    }
}

/// 初始状态：这里不需要任何 Component 样板，`CounterVmUi` 已经全部代劳。
fn initial_vm() -> CounterVm {
    let mut vm = CounterVm::default();
    vm.set_title("XML 计数器");
    vm.set_volume(35.0);
    vm.set_todos(vec![
        Todo {
            id: 1,
            title: "写 XML".to_owned(),
        },
        Todo {
            id: 2,
            title: "绑 ViewModel".to_owned(),
        },
    ]);
    vm
}

fn main() -> Result<(), Box<dyn Error>> {
    run_app(CounterVmApp::new(initial_vm()))?;
    Ok(())
}
