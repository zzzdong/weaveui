//! `<Window>` 子窗口实体：open 触发展开、close 回收、builder 建独立窗口 UI。
//!
//! 全部用 `NoLauncher` 离屏验证，不开真实 OS 窗口。

#![cfg(feature = "markup")]

use std::sync::Arc;
use std::sync::atomic::Ordering;

use weaveui::dom::Element;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::WidgetHandle;
use weaveui::window::{NoLauncher, WindowLauncher};

#[view_model(file = "tests/ui/child_window.xml", ui, title = "设置", width = 321, height = 234)]
#[derive(Default)]
struct ChildVm {
    label: String,
}

impl ChildVmCommands for ChildVm {
    fn close(&mut self) {}
}

#[view_model(file = "tests/ui/windows.xml", ui, title = "主窗口", width = 400, height = 300)]
#[derive(Default)]
struct MainVm {
    status: String,
    show: bool,
}

impl MainVmCommands for MainVm {
    fn open(&mut self) {
        self.show = true;
        self.status = "已打开".to_owned();
    }

    fn settings_closed(&mut self) {
        self.show = false;
        self.status = "已关闭".to_owned();
    }
}

fn mount(launcher: &Arc<NoLauncher>) -> (Runtime, WidgetHandle) {
    let ui = MainVmUi::new(MainVm::default()).with_launcher(Arc::clone(launcher) as Arc<dyn WindowLauncher>);
    let mut runtime = Runtime::new(420, 640);
    let handle = runtime.mount(ui);
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
    (runtime, handle)
}

fn frame(runtime: &mut Runtime) {
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
}

fn node(runtime: &mut Runtime, handle: WidgetHandle, pick: impl Fn(&MainVmView) -> Element) -> Element {
    let ui = runtime.component_mut::<MainVmUi>(handle.id).unwrap();
    pick(ui.view().unwrap())
}

fn click(runtime: &mut Runtime, target: Element) {
    let bounds = runtime.store().get(target).unwrap().layout().bounds();
    let (x, y) = (
        bounds.min_x() + bounds.width() / 2.0,
        bounds.min_y() + bounds.height() / 2.0,
    );
    runtime.pointer_down(x, y);
    frame(runtime);
    runtime.pointer_up(x, y);
    frame(runtime);
}

#[test]
fn clicking_open_requests_a_window_with_its_own_builder() {
    let launcher = Arc::new(NoLauncher::new());
    let (mut runtime, handle) = mount(&launcher);
    assert!(launcher.opened().is_empty());

    let button = node(&mut runtime, handle, |view| view.open.node());
    click(&mut runtime, button);

    let opened = launcher.opened();
    assert_eq!(opened.len(), 1, "只打开一次");
    assert_eq!(opened[0].title, "设置");
    assert_eq!((opened[0].width, opened[0].height), (321, 234));
    assert!(opened[0].builder.is_some(), "子窗口自带 UI 工厂");

    let ui = runtime.component_mut::<MainVmUi>(handle.id).unwrap();
    assert!(ui.view().unwrap().settings.is_open());
}

#[test]
fn closing_from_the_vm_releases_the_slot() {
    let launcher = Arc::new(NoLauncher::new());
    let (mut runtime, handle) = mount(&launcher);
    let button = node(&mut runtime, handle, |view| view.open.node());
    click(&mut runtime, button);

    {
        let ui = runtime.component_mut::<MainVmUi>(handle.id).unwrap();
        ui.vm_mut().set_show(false);
    }
    frame(&mut runtime);

    assert_eq!(launcher.closed().len(), 1);
    let ui = runtime.component_mut::<MainVmUi>(handle.id).unwrap();
    assert!(!ui.view().unwrap().settings.is_open());
}

#[test]
fn a_window_closed_by_its_x_button_can_be_reopened() {
    let launcher = Arc::new(NoLauncher::new());
    let (mut runtime, handle) = mount(&launcher);
    let button = node(&mut runtime, handle, |view| view.open.node());
    click(&mut runtime, button);
    assert_eq!(launcher.opened().len(), 1);

    // 模拟用户点子窗口的 X：平台把共享存活标志写成 false（票据失效）。
    let alive = launcher.opened()[0].alive.clone().expect("父槽挂了存活标志");
    alive.store(false, Ordering::SeqCst);

    // 下一帧：on-close 命令应被调用，VM 自己归位 open。
    frame(&mut runtime);
    {
        let ui = runtime.component_mut::<MainVmUi>(handle.id).unwrap();
        assert_eq!(ui.vm().status, "已关闭", "on-close 命令被调用");
        assert!(!ui.vm().show, "VM 被命令归位");
        assert!(!ui.view().unwrap().settings.is_open());
    }

    // 再点一次「打开」：父槽应当回收旧票据并重新发起打开请求。
    click(&mut runtime, button);
    assert_eq!(launcher.opened().len(), 2, "外部关闭后应能立刻再打开");
    let ui = runtime.component_mut::<MainVmUi>(handle.id).unwrap();
    assert!(ui.view().unwrap().settings.is_open());
}

#[test]
fn the_builder_mounts_the_child_ui_in_a_fresh_runtime() {
    let launcher = Arc::new(NoLauncher::new());
    let (mut runtime, handle) = mount(&launcher);
    let button = node(&mut runtime, handle, |view| view.open.node());
    click(&mut runtime, button);

    let opened = launcher.opened();
    let builder = opened[0].builder.clone().expect("工厂存在");
    let child_launcher: Arc<dyn WindowLauncher> = Arc::new(NoLauncher::new());
    let mut child = Runtime::new(360, 260);
    builder(&mut child, child_launcher);

    assert!(
        !child.store().children(child.store().root()).is_empty(),
        "子窗口 UI 已挂进它自己的 Runtime"
    );
    let _ = (runtime, handle);
}
