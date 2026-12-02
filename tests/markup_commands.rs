//! `#[view_model]` 生成的命令 trait 的集成测试：
//! XML 里的每个动作 → 一个 trait 方法，`view.dispatch` 直接调用实现。
//!
//! 全部走真实交互（点击 / 打字 / 拖滑块），不伪造 `RawCommand`。

#![cfg(feature = "markup")]

use weaveui::dom::{Element, EventFlow, NodeData, RawCommand, UiEvent};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::{Component, Ctx, WidgetHandle};

#[view_model(file = "tests/ui/commands.xml")]
#[derive(Default)]
struct ProbeVm {
    last: String,
    name: String,
    level: f64,
    count: f64,
}

/// 由 XML 生成的接口：实现者提供"命令要做什么"。
impl ProbeVmCommands for ProbeVm {
    fn rename(&mut self, value: &str) {
        self.name = value.to_owned();
        self.last = format!("rename:{value}");
    }

    fn set_level(&mut self, value: f64) {
        self.level = value;
        self.last = format!("level:{value}");
    }

    fn set_count(&mut self, value: &str) {
        self.count = value.parse().unwrap_or(self.count);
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

#[derive(Default)]
struct App {
    vm: ProbeVm,
    view: Option<ProbeVmView>,
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let view = ProbeVmView::build(cx, &self.vm);
        let root = view.root;
        self.view = Some(view);
        root
    }

    fn on(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        match &mut self.view {
            Some(view) => view.on_event(event, cx),
            None => EventFlow::Pass,
        }
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let Some(view) = &mut self.view else {
            return false;
        };
        // 派发给 trait 实现；命令改了哪些字段是黑盒，随后重放一次绑定。
        if !view.dispatch(command, cx, &mut self.vm) {
            return false;
        }
        view.apply_all(cx, &self.vm);
        true
    }
}

fn mount() -> (Runtime, WidgetHandle) {
    let mut runtime = Runtime::new(420, 640);
    let handle = runtime.mount(App::default());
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

fn node(runtime: &mut Runtime, handle: WidgetHandle, pick: impl Fn(&ProbeVmView) -> Element) -> Element {
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    pick(app.view.as_ref().unwrap())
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
fn a_click_calls_the_generated_method_and_replays_bindings() {
    let (mut runtime, handle) = mount();
    let bump = node(&mut runtime, handle, |view| view.bump.node());
    let last = node(&mut runtime, handle, |view| view.last.node());
    assert_eq!(text_of(&runtime, last), "");

    click(&mut runtime, bump);

    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.last, "bump", "trait 方法被调用");
    assert_eq!(app.vm.level, 1.0);
    assert_eq!(text_of(&runtime, last), "bump", "apply_all 把结果写回节点");
}

#[test]
fn list_rows_pass_their_index() {
    let (mut runtime, handle) = mount();
    let row = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.view.as_ref().unwrap().list.row_node(1).expect("第二行")
    };
    click(&mut runtime, row);

    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.last, "pick:1");
}

#[test]
fn typing_reaches_the_trait_as_a_str() {
    let (mut runtime, handle) = mount();
    let field = node(&mut runtime, handle, |view| view.name.node());
    click(&mut runtime, field);

    runtime.key("a", Some("a"), false, false);
    frame(&mut runtime);

    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.name, "a");
    assert_eq!(app.vm.last, "rename:a");
}

#[test]
fn dragging_the_slider_reaches_the_trait_as_a_number() {
    let (mut runtime, handle) = mount();
    let slider = node(&mut runtime, handle, |view| view.level.node());
    let bounds = runtime.store().get(slider).unwrap().layout().bounds();
    // 点在 80% 位置：值应当明显大于 0
    let x = bounds.min_x() + bounds.width() * 0.8;
    let y = bounds.min_y() + bounds.height() / 2.0;
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert!(app.vm.level > 5.0, "80% 位置应当落在高值区：{}", app.vm.level);
    assert!(app.vm.last.starts_with("level:"), "{}", app.vm.last);
}

#[test]
fn input_number_steppers_and_typing_reach_on_change() {
    let (mut runtime, handle) = mount();
    let root = node(&mut runtime, handle, |view| view.count.node());
    let parts = runtime.store().children(root).to_vec();
    assert_eq!(parts.len(), 3, "减号 / 输入框 / 加号");
    let (dec, field, inc) = (parts[0], parts[1], parts[2]);

    // 点 + 两次：控件内部步进，绑定层归一化成 TextChanged 交给 on-change。
    click(&mut runtime, inc);
    click(&mut runtime, inc);
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.count, 2.0);
    assert_eq!(app.vm.last, "count:2");
    frame(&mut runtime);

    click(&mut runtime, dec);
    assert_eq!(runtime.component_mut::<App>(handle.id).unwrap().vm.count, 1.0);

    // 在内部输入框里替换文本：同样走 on-change。
    let center = runtime.store().get(field).unwrap().layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    frame(&mut runtime);
    runtime.pointer_up(center.x, center.y);
    frame(&mut runtime);
    runtime.edit(weaveui::dom::EditAction::Replace("7".into()));
    frame(&mut runtime);

    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.count, 7.0);
    assert_eq!(app.vm.last, "count:7");
}

#[test]
fn control_managed_commands_do_not_go_through_the_trait() {
    let (mut runtime, handle) = mount();
    let panel = node(&mut runtime, handle, |view| view.panel.node());
    let before = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.last.clone()
    };
    assert_eq!(before, "");

    // 点折叠面板标题：控件自己展开，不该产生业务动作
    let bounds = runtime.store().get(panel).unwrap().layout().bounds();
    let (x, y) = (bounds.min_x() + bounds.width() / 2.0, bounds.min_y() + 10.0);
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    let content = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        assert_eq!(app.vm.last, "", "没走 trait");
        app.view.as_ref().unwrap().panel.content_parent()
    };
    assert_ne!(
        runtime.store().get(content).unwrap().style().layout.display,
        weaveui::dom::Display::None,
        "控件自己处理了"
    );
}
