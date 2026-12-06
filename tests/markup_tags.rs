//! 展示类 / 复合控件标签的集成测试：Alert / Card / Empty / List / RadioGroup /
//! Steps / Pagination / Breadcrumb。

#![cfg(feature = "markup")]

use weaveui::dom::{Display, Element, EventFlow, NodeData, RawCommand, UiEvent};
use weaveui::markup::CommandFlow;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::{Component, Ctx, WidgetHandle};

#[view_model(file = "tests/ui/tags.xml")]
#[derive(Default)]
struct TagsVm {
    message: String,
    step: usize,
    page: usize,
}

#[derive(Default)]
struct App {
    vm: TagsVm,
    view: Option<TagsVmView>,
    picked: Vec<usize>,
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let view = TagsVmView::build(cx, &self.vm);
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
            TagsVmAction::PickList(index) => {
                self.picked.push(index);
                view.list.choose(cx, Some(index));
            }
            TagsVmAction::PickRadio(index) => {
                self.picked.push(index);
                view.radio.choose(cx, Some(index));
            }
            TagsVmAction::PickPage(index) => {
                self.picked.push(index);
                // 分页的点击载荷是页码（从 1 起）
                view.pages.choose(cx, Some(index));
                self.vm.set_page(index);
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

fn mount() -> (Runtime, WidgetHandle) {
    let mut runtime = Runtime::new(460, 800);
    let handle = runtime.mount(App::default());
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
    (runtime, handle)
}

fn frame(runtime: &mut Runtime) {
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
}

/// 子树里所有文本（DFS），用来断言"文案写进了正确的节点"。
fn texts(runtime: &Runtime, root: Element) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if let Some(entry) = runtime.store().get(node)
            && let NodeData::Text { content, .. } = entry.data()
        {
            out.push(content.to_string());
        }
        stack.extend(runtime.store().children(node).iter().rev().copied());
    }
    out
}

#[test]
fn alert_text_binding_rewrites_only_the_message() {
    let (mut runtime, handle) = mount();
    let alert = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.view.as_ref().unwrap().alert.node()
    };
    let broken = texts(&runtime, alert).len();

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_message("磁盘只剩 3%");
    }
    frame(&mut runtime);

    let after = texts(&runtime, alert);
    assert!(after.iter().any(|text| text == "磁盘只剩 3%"), "{after:?}");
    assert_eq!(after.len(), broken, "只换文案，不新增/删除节点");
}

#[test]
fn card_children_land_in_the_body_not_the_root() {
    let (mut runtime, handle) = mount();
    let (card, body, inside) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.card.node(), view.card.content_parent(), view.inside.node())
    };
    assert_ne!(card, body, "Card 的内容区不是根节点");
    assert_eq!(runtime.store().parent_of(inside), Some(body));
    assert_eq!(texts(&runtime, card), ["卡片", "主体内容"]);
}

#[test]
fn list_and_radio_report_the_clicked_index() {
    let (mut runtime, handle) = mount();
    let (list_row, radio_row) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (
            view.list.row_node(2).expect("第三行"),
            view.radio.row_node(1).expect("第二项"),
        )
    };

    let click = |key: Element| RawCommand::Click {
        target: handle.id,
        key: Some(key),
        clicks: 1,
    };
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    let view = app.view.as_ref().unwrap();
    assert_eq!(view.action_of(&click(list_row)), Some(TagsVmAction::PickList(2)));
    assert_eq!(view.action_of(&click(radio_row)), Some(TagsVmAction::PickRadio(1)));
}

#[test]
fn clicking_a_list_row_selects_it_in_the_control() {
    let (mut runtime, handle) = mount();
    let row = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.view.as_ref().unwrap().list.row_node(2).expect("第三行")
    };
    let bounds = runtime.store().get(row).expect("行存在").layout().bounds();
    let (x, y) = (
        bounds.min_x() + bounds.width() / 2.0,
        bounds.min_y() + bounds.height() / 2.0,
    );

    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    let (row0, row2) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        assert_eq!(app.picked, vec![2], "点击载荷是行下标");
        let list = &app.view.as_ref().unwrap().list;
        (list.row_node(0).unwrap(), list.row_node(2).unwrap())
    };
    assert_ne!(
        runtime.store().get(row2).unwrap().style().visual.background,
        runtime.store().get(row0).unwrap().style().visual.background,
        "宿主 choose 之后选中行样式跟着变"
    );
}

#[test]
fn steps_and_pagination_bind_numbers() {
    let (mut runtime, handle) = mount();
    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_step(1);
        app.vm.set_page(4);
    }
    frame(&mut runtime);

    let (mark0, mark2) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let steps = &app.view.as_ref().unwrap().steps;
        (steps.mark_root(0).unwrap(), steps.mark_root(2).unwrap())
    };
    assert_ne!(
        runtime.store().get(mark2).unwrap().style().visual.background,
        runtime.store().get(mark0).unwrap().style().visual.background,
        "当前步标记应与未完成步不同"
    );
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.view.as_ref().unwrap().pages.selected_index(), Some(4));
}

#[test]
fn pagination_click_maps_page_numbers() {
    let (mut runtime, handle) = mount();
    let (third, root) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.pages.row_node(3).expect("第 3 页按钮"), view.pages.node())
    };
    let children = runtime.store().children(root).to_vec();
    let (prev, next) = (children[0], children[children.len() - 1]);
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    let click = |key| RawCommand::Click {
        target: handle.id,
        key: Some(key),
        clicks: 1,
    };
    assert_eq!(
        app.view.as_ref().unwrap().action_of(&click(third)),
        Some(TagsVmAction::PickPage(3))
    );
    assert_eq!(
        app.view.as_ref().unwrap().action_of(&click(prev)),
        None,
        "第 1 页的上一页禁用"
    );
    assert_eq!(
        app.view.as_ref().unwrap().action_of(&click(next)),
        Some(TagsVmAction::PickPage(2)),
        "下一页映射到 current + 1"
    );
}

#[test]
fn collapse_toggles_itself_and_reports_consumed() {
    let (mut runtime, handle) = mount();
    let (panel, body) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.panel.node(), view.panel.content_parent())
    };
    assert_eq!(
        runtime.store().get(body).unwrap().style().layout.display,
        Display::None,
        "默认收起"
    );

    // 点标题行（面板顶部）
    let bounds = runtime.store().get(panel).unwrap().layout().bounds();
    let x = bounds.min_x() + bounds.width() / 2.0;
    let y = bounds.min_y() + 10.0;
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        assert!(app.picked.is_empty(), "不该被当成业务动作");
    }
    assert_eq!(
        runtime.store().get(body).unwrap().style().layout.display,
        Display::Flex,
        "控件自己处理了 Click，不需要 VM 动作"
    );
}

#[test]
fn static_tags_materialize_their_rows() {
    let (mut runtime, handle) = mount();
    let (empty, crumb) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.empty.node(), view.crumb.node())
    };
    assert_eq!(texts(&runtime, empty), ["暂无数据"]);
    assert_eq!(texts(&runtime, crumb), ["首页", "列表", "详情"]);
}
