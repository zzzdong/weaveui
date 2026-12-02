//! 最小 XML Counter：视图在 `xml_counter.xml`，业务只剩数据 + 一个命令方法。
//!
//! `#[view_model(..., ui)]` 生成的 `CounterVmUi` 代劳 `Component` 的全部样板；
//! 对照 `counter.rs`：那里手写 `build` / `command`，这里只写 `increment`。
//!
//! 运行：`cargo run --example xml_counter --features markup`（需要图形环境）。

use std::error::Error;

use weaveui::view_model;
use weaveui::window::run_app;

#[view_model(
    file = "examples/xml_counter.xml",
    ui,
    title = "weaveui · Counter（XML）",
    width = 280,
    height = 160
)]
#[derive(Default)]
struct CounterVm {
    count: i64,
}

/// XML 的 `on-click="Increment"` 生成了这个方法。
impl CounterVmCommands for CounterVm {
    fn increment(&mut self) {
        self.count += 1;
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    run_app(CounterVmApp::new(CounterVm::default()))?;
    Ok(())
}
