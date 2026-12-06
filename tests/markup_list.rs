//! 重复区（`<for>`）的集成测试：按 key 复用、增删、重排、行动作下标。

#![cfg(feature = "markup")]

use weaveui::dom::{Element, EventFlow, NodeData, RawCommand, UiEvent};
use weaveui::markup::CommandFlow;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::{Component, Ctx, WidgetHandle};

#[derive(Debug, Default)]
struct Item {
    id: i64,
    name: String,
}

#[view_model(file = "tests/ui/list.xml")]
#[derive(Default)]
struct ListVm {
    total: usize,
    rows: Vec<Item>,
}

struct App {
    vm: ListVm,
    view: Option<ListVmView>,
    picked: Option<usize>,
}

impl App {
    fn new(items: Vec<Item>) -> Self {
        let mut vm = ListVm::default();
        vm.set_total(items.len());
        vm.set_rows(items);
        Self {
            vm,
            view: None,
            picked: None,
        }
    }
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let view = ListVmView::build(cx, &self.vm);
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
        let action = match view.handle_command(command, cx) {
            CommandFlow::Action(action) => action,
            CommandFlow::Consumed => return true,
            CommandFlow::Ignored => return false,
        };
        match action {
            ListVmAction::Pick(index) => self.picked = Some(index),
            ListVmAction::Remove(index) => {
                let mut rows = std::mem::take(&mut self.vm.rows);
                rows.remove(index);
                self.vm.set_total(rows.len());
                self.vm.set_rows(rows);
            }
        }
        view.flush(cx, &mut self.vm);
        true
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        if let Some(view) = &mut self.view {
            view.flush(cx, &mut self.vm);
        }
    }
}

fn item(id: i64, name: &str) -> Item {
    Item {
        id,
        name: name.to_owned(),
    }
}

fn mount(items: Vec<Item>) -> (Runtime, WidgetHandle) {
    let mut runtime = Runtime::new(420, 640);
    let handle = runtime.mount(App::new(items));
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

fn container(runtime: &mut Runtime, handle: WidgetHandle) -> Element {
    let app = runtime.component_mut::<App>(handle.id).expect("实例存在");
    app.view.as_ref().expect("build 后才有 view").rows.container()
}

fn row_roots(runtime: &mut Runtime, handle: WidgetHandle) -> Vec<Element> {
    let app = runtime.component_mut::<App>(handle.id).expect("实例存在");
    let view = app.view.as_ref().expect("build 后才有 view");
    (0..view.rows.len())
        .map(|index| view.rows.row(index).expect("行存在").row.node())
        .collect()
}

fn labels(runtime: &mut Runtime, handle: WidgetHandle) -> Vec<String> {
    let nodes: Vec<Element> = {
        let app = runtime.component_mut::<App>(handle.id).expect("实例存在");
        let view = app.view.as_ref().expect("build 后才有 view");
        (0..view.rows.len())
            .map(|index| view.rows.row(index).expect("行存在").label.node())
            .collect()
    };
    nodes.into_iter().map(|node| text_of(runtime, node)).collect()
}

fn replace_rows(runtime: &mut Runtime, handle: WidgetHandle, rows: Vec<Item>) {
    let app = runtime.component_mut::<App>(handle.id).expect("实例存在");
    let total = rows.len();
    app.vm.set_total(total);
    app.vm.set_rows(rows);
}

#[test]
fn one_row_per_item_with_bound_text() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙"), item(3, "丙")]);
    let box_node = container(&mut runtime, handle);

    assert_eq!(runtime.store().children(box_node).len(), 3);
    assert_eq!(labels(&mut runtime, handle), ["甲", "乙", "丙"]);
}

#[test]
fn rows_are_reused_by_key_and_new_rows_append() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙")]);
    let before = row_roots(&mut runtime, handle);

    replace_rows(
        &mut runtime,
        handle,
        vec![item(1, "甲改"), item(2, "乙"), item(3, "丙")],
    );
    frame(&mut runtime);

    let after = row_roots(&mut runtime, handle);
    assert_eq!(&after[..2], &before[..], "同 key 的行必须复用同一批节点");
    assert_eq!(labels(&mut runtime, handle), ["甲改", "乙", "丙"]);
    // append 场景不动已有行的顺序
    let box_node = container(&mut runtime, handle);
    assert_eq!(runtime.store().children(box_node), &after[..]);
}

#[test]
fn removing_a_row_drops_exactly_that_subtree() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙"), item(3, "丙")]);
    let before = row_roots(&mut runtime, handle);

    replace_rows(&mut runtime, handle, vec![item(1, "甲"), item(3, "丙")]);
    frame(&mut runtime);

    let after = row_roots(&mut runtime, handle);
    assert_eq!(after, vec![before[0], before[2]], "保留下来的行仍是原节点");
    assert!(runtime.store().get(before[1]).is_none(), "被删的行整体回收");
    assert_eq!(labels(&mut runtime, handle), ["甲", "丙"]);
}

#[test]
fn reordering_items_moves_nodes_instead_of_rebuilding() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙"), item(3, "丙")]);
    let before = row_roots(&mut runtime, handle);

    replace_rows(&mut runtime, handle, vec![item(3, "丙"), item(1, "甲"), item(2, "乙")]);
    frame(&mut runtime);

    let after = row_roots(&mut runtime, handle);
    assert_eq!(after, vec![before[2], before[0], before[1]], "换顺序只移动，不重建");
    let box_node = container(&mut runtime, handle);
    assert_eq!(
        runtime.store().children(box_node),
        &after[..],
        "DOM 顺序必须跟数据顺序一致"
    );
    assert_eq!(labels(&mut runtime, handle), ["丙", "甲", "乙"]);
}

#[test]
fn row_actions_carry_the_row_index() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙")]);
    let (row_node, remove_node) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let row = app.view.as_ref().unwrap().rows.row(1).unwrap();
        (row.row.node(), row.remove.node())
    };

    let click = |key: Element| RawCommand::Click {
        target: handle.id,
        key: Some(key),
        clicks: 1,
    };
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(
        app.view.as_ref().unwrap().action_of(&click(row_node)),
        Some(ListVmAction::Pick(1))
    );
    assert_eq!(
        app.view.as_ref().unwrap().action_of(&click(remove_node)),
        Some(ListVmAction::Remove(1))
    );
}

#[test]
fn clicking_a_row_button_runs_the_indexed_action() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙")]);
    let remove = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.view.as_ref().unwrap().rows.row(0).unwrap().remove.node()
    };

    let bounds = runtime.store().get(remove).unwrap().layout().bounds();
    let x = bounds.min_x() + bounds.width() / 2.0;
    let y = bounds.min_y() + bounds.height() / 2.0;
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    assert_eq!(labels(&mut runtime, handle), ["乙"]);
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.total, 1, "动作里改 VM 后 flush 生效");
}

#[test]
fn clearing_the_list_empties_the_container() {
    let (mut runtime, handle) = mount(vec![item(1, "甲"), item(2, "乙")]);
    let before = row_roots(&mut runtime, handle);

    replace_rows(&mut runtime, handle, Vec::new());
    frame(&mut runtime);

    assert_eq!(row_roots(&mut runtime, handle), Vec::<Element>::new());
    let box_node = container(&mut runtime, handle);
    assert!(runtime.store().children(box_node).is_empty());
    for node in before {
        assert!(runtime.store().get(node).is_none());
    }
}
