//! 最小 XML Counter：视图在 `xml_counter.xml`，业务只剩数据 + 三个命令方法。
//!
//! `#[view_model(..., ui)]` 生成的 `CounterVmUi` 代劳 `Component` 的全部样板；
//! 对照 `counter.rs`：那里手写 `build` / `command`，这里只写加减与重置。
//!
//! 运行：`cargo run --example xml_counter --features markup`（需要图形环境）。

use std::error::Error;

use weaveui::view_model;
use weaveui::window::run_app;

#[view_model(
    file = "examples/xml_counter.xml",
    ui,
    title = "weaveui · Counter（XML）",
    width = 360,
    height = 220
)]
#[derive(Default)]
struct CounterVm {
    count: i64,
}

/// XML 的 `on-click` 分别生成 `increment` / `decrement` / `reset`。
impl CounterVmCommands for CounterVm {
    fn increment(&mut self) {
        self.count += 1;
    }

    fn decrement(&mut self) {
        self.count -= 1;
    }

    fn reset(&mut self) {
        self.count = 0;
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    run_app(CounterVmApp::new(CounterVm::default()))?;
    Ok(())
}
