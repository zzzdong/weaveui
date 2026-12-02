//! `Ref<T>` + 帧末版本扫描：绑定路径与字段脏位路径并行，互不干扰。

#![cfg(feature = "markup")]

use weaveui::dom::{Display, Element, PrimitiveState, Style};
use weaveui::markup::Ref;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::WidgetHandle;

#[derive(Debug, Default, Clone)]
struct RefRow {
    id: i64,
    name: String,
}

#[view_model(file = "tests/ui/ref.xml", ui)]
#[derive(Default)]
struct RefVm {
    title: String,
    count: Ref<i64>,
    name: Ref<String>,
    level: Ref<f64>,
    show: Ref<bool>,
    rows: Ref<Vec<RefRow>>,
    open: Ref<bool>,
}

impl RefVmCommands for RefVm {
    fn retitle(&mut self) {
        self.set_title("普通字段".to_owned());
    }

    fn increment(&mut self) {
        self.count.set(self.count.get() + 1);
    }

    fn rename(&mut self, value: &str) {
        self.name.set(value.to_owned());
    }

    fn set_level(&mut self, value: f64) {
        self.level.set(value);
    }

    fn toggle(&mut self) {
        let show = !self.show.get();
        self.show.set(show);
    }

    fn add(&mut self) {
        self.rows.update(|rows| {
            let id = rows.len() as i64 + 1;
            rows.push(RefRow {
                id,
                name: format!("行 {id}"),
            });
        });
    }

    fn remove(&mut self, index: usize) {
        self.rows.update(|rows| {
            if index < rows.len() {
                rows.remove(index);
            }
        });
    }

    fn ask(&mut self) {
        self.open.set(true);
    }

    fn close(&mut self) {
        self.open.set(false);
    }
}

fn initial_vm() -> RefVm {
    let mut vm = RefVm::default();
    vm.set_title("开始");
    vm.show.set(true);
    vm.rows.set(vec![
        RefRow {
            id: 1,
            name: "甲".to_owned(),
        },
        RefRow {
            id: 2,
            name: "乙".to_owned(),
        },
    ]);
    vm
}

fn mount() -> (Runtime, WidgetHandle) {
    let mut runtime = Runtime::new(420, 640);
    let handle = runtime.mount(RefVmUi::new(initial_vm()));
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
    (runtime, handle)
}

fn frame(runtime: &mut Runtime) {
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
}

fn node_of(runtime: &mut Runtime, handle: WidgetHandle, pick: impl Fn(&RefVmView) -> Element) -> Element {
    let ui = runtime.component_mut::<RefVmUi>(handle.id).expect("外壳已挂载");
    pick(ui.view().expect("视图已物化"))
}

fn text_of(runtime: &Runtime, node: Element) -> String {
    match runtime.store().get(node).expect("节点存在").data() {
        weaveui::dom::NodeData::Text { content, .. } => content.to_string(),
        other => panic!("不是文本节点：{other:?}"),
    }
}

fn style_of(runtime: &Runtime, node: Element) -> Style {
    let node = runtime.store().get(node).expect("节点存在");
    Style {
        layout: *node.layout_style(),
        visual: node.visual().clone(),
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
fn ref_binding_runs_on_version_change_without_setters_or_dirty_bits() {
    let (mut runtime, handle) = mount();
    let title = node_of(&mut runtime, handle, |view| view.title.node());
    let retitle = node_of(&mut runtime, handle, |view| view.retitle.node());
    let count = node_of(&mut runtime, handle, |view| view.count.node());
    let inc = node_of(&mut runtime, handle, |view| view.inc.node());
    assert_eq!(text_of(&runtime, count), "0");

    click(&mut runtime, retitle);
    assert_eq!(text_of(&runtime, title), "普通字段", "普通字段仍走脏位路径");

    click(&mut runtime, inc);
    assert_eq!(text_of(&runtime, count), "1", "命令里 Ref::set 后下一帧写回 DOM");
    {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        assert_eq!(ui.vm().dirty(), 0, "Ref 字段不占 setter 脏位");
    }

    // Ref 是共享句柄：即使不经 VM setter，外部也能驱动绑定。
    let shared = {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        ui.vm().count.clone()
    };
    shared.set(42);
    frame(&mut runtime);
    assert_eq!(text_of(&runtime, count), "42");

    frame(&mut runtime);
    assert_eq!(text_of(&runtime, count), "42", "版本未变时不重复写");
}

#[test]
fn ref_covers_text_str_number_visible_and_repeat_bindings() {
    let (mut runtime, handle) = mount();
    let name = node_of(&mut runtime, handle, |view| view.name.node());
    let name_field = node_of(&mut runtime, handle, |view| view.name_field.node());
    let detail = node_of(&mut runtime, handle, |view| view.detail.node());
    let row_container = node_of(&mut runtime, handle, |view| view.rows.container());

    {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        ui.vm().name.set("张三".to_owned());
        ui.vm().level.set(7.0);
    }
    frame(&mut runtime);
    assert_eq!(text_of(&runtime, name), "张三");
    let input_value = match &runtime.store().get(name_field).unwrap().state().primitive {
        PrimitiveState::TextInput(input) => input.value(),
        _ => panic!("输入框节点状态不符"),
    };
    assert_eq!(input_value, "张三");

    {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        ui.vm().show.set(false);
    }
    frame(&mut runtime);
    assert_eq!(style_of(&runtime, detail).layout.display, Display::None);
    assert_eq!(runtime.store().children(detail).len(), 1, "<if> 子树常驻");

    let add = node_of(&mut runtime, handle, |view| view.add.node());
    click(&mut runtime, add);
    assert_eq!(
        runtime.store().children(row_container).len(),
        3,
        "<for> 按 key 复用并新增行"
    );
    let first_row = runtime.store().children(row_container)[0];
    let first_label = runtime.store().children(first_row)[0];
    assert_eq!(text_of(&runtime, first_label), "甲");
}

#[test]
fn ref_dialog_open_and_panel_bindings_follow_the_same_scan() {
    let (mut runtime, handle) = mount();
    let ask = node_of(&mut runtime, handle, |view| view.ask.node());
    let close = node_of(&mut runtime, handle, |view| view.confirm.as_ref().unwrap().close.node());
    let dialog_text = node_of(&mut runtime, handle, |view| {
        view.confirm.as_ref().unwrap().dialog_text.node()
    });

    click(&mut runtime, ask);
    {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        assert!(ui.view().unwrap().confirm.as_ref().unwrap().is_open());
    }

    {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        ui.vm().name.set("对话框内容".to_owned());
    }
    frame(&mut runtime);
    assert_eq!(text_of(&runtime, dialog_text), "对话框内容", "面板绑定也走 Ref 扫描");

    click(&mut runtime, close);
    {
        let ui = runtime.component_mut::<RefVmUi>(handle.id).unwrap();
        assert!(!ui.view().unwrap().confirm.as_ref().unwrap().is_open());
    }
}

#[test]
fn one_ref_updates_every_view_that_shares_it() {
    let shared = Ref::new(1_i64);
    let first = RefVm {
        count: shared.clone(),
        ..RefVm::default()
    };
    let second = RefVm {
        count: shared.clone(),
        ..RefVm::default()
    };

    let mut one = Runtime::new(420, 640);
    let a = one.mount(RefVmUi::new(first));
    let mut two = Runtime::new(420, 640);
    let b = two.mount(RefVmUi::new(second));
    frame(&mut one);
    frame(&mut two);

    let a_count = node_of(&mut one, a, |view| view.count.node());
    let b_count = node_of(&mut two, b, |view| view.count.node());
    shared.set(9);
    frame(&mut one);
    frame(&mut two);
    assert_eq!(text_of(&one, a_count), "9");
    assert_eq!(text_of(&two, b_count), "9");
}
