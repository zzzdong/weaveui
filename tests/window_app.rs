//! `#[view_model(..., ui)]` 生成的窗口应用：WindowApp 契约与 launcher 注入。

#![cfg(feature = "markup")]

use std::sync::Arc;

use weaveui::id::WidgetId;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::window::{NoLauncher, WindowApp, WindowLauncher};

#[view_model(file = "tests/ui/commands.xml", ui, title = "窗口测试", width = 321, height = 234)]
#[derive(Default)]
struct ShellVm {
    last: String,
    name: String,
    level: f64,
}

impl ShellVmCommands for ShellVm {
    fn rename(&mut self, value: &str) {
        self.last = value.to_owned();
        self.name = value.to_owned();
    }
    fn set_level(&mut self, value: f64) {
        self.level = value;
    }
    fn set_count(&mut self, _value: &str) {}
    fn pick(&mut self, index: usize) {
        self.last = index.to_string();
    }
    fn bump(&mut self) {}
}

#[test]
fn the_generated_app_carries_window_options() {
    let app = ShellVmApp::new(ShellVm::default());
    let options = app.options();
    assert_eq!(options.title, "窗口测试");
    assert_eq!((options.width, options.height), (321, 234));
    assert!(options.builder.is_none(), "应用本身走 AppHandler，不带工厂");
}

#[test]
fn the_generated_app_builds_a_mountable_ui() {
    let launcher: Arc<dyn WindowLauncher> = Arc::new(NoLauncher::new());
    let ui = ShellVmApp::new(ShellVm::default()).build_ui(Arc::clone(&launcher));

    let mut runtime = Runtime::new(400, 300);
    let handle = runtime.mount(ui);
    assert_ne!(handle.id, WidgetId::null());
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);

    let ui = runtime.component_mut::<ShellVmUi>(handle.id).expect("外壳已挂载");
    assert!(ui.view().is_some());
    assert!(
        ui.view().expect("视图就绪").launcher().is_some(),
        "launcher 由 App 注入到 View"
    );
}
