//! `#[view_model(..., ui)]`：生成的 `{Vm}Ui` 外壳把 `Component` 样板全部代劳。
//!
//! 这里只写"数据 + 命令实现"，没有 `impl Component`。

#![cfg(feature = "markup")]

use weaveui::dom::{Element, NodeData};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::WidgetHandle;

#[view_model(file = "tests/ui/commands.xml", ui)]
#[derive(Default)]
struct ShellVm {
    last: String,
    name: String,
    level: f64,
}

impl ShellVmCommands for ShellVm {
    fn rename(&mut self, value: &str) {
        self.name = value.to_owned();
        self.last = format!("rename:{value}");
    }

    fn set_level(&mut self, value: f64) {
        self.level = value;
        self.last = format!("level:{value}");
    }

    fn set_count(&mut self, value: &str) {
        self.last = format!("count:{value}");
    }

    fn pick(&mut self, index: usize) {
        self.last = format!("pick:{index}");
    }

    fn bump(&mut self) {
        self.level += 1.0;
        self.last = "bump".to_owned();
    }
}

fn mount() -> (Runtime, WidgetHandle) {
    let mut runtime = Runtime::new(420, 640);
    let handle = runtime.mount(ShellVmUi::new(ShellVm::default()));
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
    (runtime, handle)
}

fn frame(runtime: &mut Runtime) {
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
}

fn text_of(runtime: &Runtime, node: Element) -> String {
    match runtime.store().get(node).expect("节点存在").data() {
        NodeData::Text { content, .. } => content.to_string(),
        other => panic!("不是文本节点：{other:?}"),
    }
}

fn click(runtime: &mut Runtime, target: Element) {
    let bounds = runtime.store().get(target).expect("节点已布局").layout().bounds();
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
fn the_shell_mounts_without_any_widget_impl() {
    let (mut runtime, handle) = mount();
    let ui = runtime.component_mut::<ShellVmUi>(handle.id).expect("外壳已挂载");
    assert!(ui.view().is_some(), "build 之后视图就绪");
    assert_eq!(ui.vm().last, "");
}

#[test]
fn commands_reach_the_trait_and_the_dom() {
    let (mut runtime, handle) = mount();
    let (bump, last) = {
        let ui = runtime.component_mut::<ShellVmUi>(handle.id).unwrap();
        let view = ui.view().unwrap();
        (view.bump.node(), view.last.node())
    };

    click(&mut runtime, bump);

    let ui = runtime.component_mut::<ShellVmUi>(handle.id).unwrap();
    assert_eq!(ui.vm().last, "bump");
    assert_eq!(ui.vm().level, 1.0);
    assert_eq!(text_of(&runtime, last), "bump", "外壳代劳了 dispatch + apply_all");
}

#[test]
fn editing_the_vm_from_outside_refreshes_next_frame() {
    let (mut runtime, handle) = mount();
    let last = {
        let ui = runtime.component_mut::<ShellVmUi>(handle.id).unwrap();
        ui.view().unwrap().last.node()
    };

    {
        let ui = runtime.component_mut::<ShellVmUi>(handle.id).unwrap();
        ui.vm_mut().set_last("外部改的"); // setter 记脏
    }
    frame(&mut runtime);

    assert_eq!(text_of(&runtime, last), "外部改的", "每帧 tick 会把脏字段写回");
}
