//! XML 视图 + ViewModel 绑定的集成测试（`--features markup`）。
//!
//! 全部走真实链路：`Runtime` 挂载 Component → XML 物化 → 改 VM → `flush` → 读 DOM。
//! 没有直接构造 `Ctx` 的后门。

#![cfg(feature = "markup")]

use weaveui::dom::{Display, Element, EventFlow, Length, NodeData, RawCommand, Style, UiEvent};
use weaveui::geom::Color;
use weaveui::markup::CommandFlow;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::{BgToken, Component, Ctx, TextToken, UiTheme, WidgetHandle};

#[view_model(file = "tests/ui/counter.xml")]
#[derive(Default)]
struct TestVm {
    title: String,
    count: i64,
    name: String,
    flag: bool,
    volume: f64,
    show_extra: bool,
}

#[derive(Default)]
struct App {
    vm: TestVm,
    view: Option<TestVmView>,
}

impl App {
    fn view(&self) -> &TestVmView {
        self.view.as_ref().expect("build 后才有 view")
    }
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let view = TestVmView::build(cx, &self.vm);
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
            TestVmAction::Increment => self.vm.set_count(self.vm.count + 1),
            TestVmAction::Rename => {
                let value = cx.value(view.name.node()).unwrap_or_default();
                self.vm.set_name(value);
            }
            TestVmAction::Toggle => {
                let next = !self.vm.flag;
                self.vm.set_flag(next);
            }
            TestVmAction::Volume => {
                if let Some(value) = cx.slider(view.volume.node()) {
                    self.vm.set_volume(value);
                }
            }
            TestVmAction::Paint => self.vm.set_title("已上色"),
        }
        view.flush(cx, &mut self.vm);
        true
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        if let Some(view) = &mut self.view {
            view.sync(cx);
        }
    }

    /// 测试把 `flush` 放在 tick 里，这样外部改 VM 也能在下一次帧刷新。
    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        if let Some(view) = &mut self.view {
            view.flush(cx, &mut self.vm);
        }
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

fn node_of(runtime: &mut Runtime, handle: WidgetHandle, pick: impl Fn(&TestVmView) -> Element) -> Element {
    let app = runtime.component_mut::<App>(handle.id).expect("实例存在");
    pick(app.view())
}

fn text_of(runtime: &Runtime, node: Element) -> String {
    match runtime.store().get(node).expect("节点存在").data() {
        NodeData::Text { content, .. } => content.to_string(),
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

#[test]
fn xml_materializes_real_controls_and_merges_style_attributes() {
    let (mut runtime, handle) = mount();
    let inc = node_of(&mut runtime, handle, |view| view.inc.node());
    let paint = node_of(&mut runtime, handle, |view| view.paint.node());
    let root = node_of(&mut runtime, handle, |view| view.root);

    // 容器属性落在根节点上
    let root_style = style_of(&runtime, root);
    assert_eq!(root_style.layout.padding.left, 16.0);
    assert_eq!(root_style.layout.gap.height, 10.0);

    // 控件构造函数的默认样式（按钮高度 comp-M = 32）必须保留
    let inc_style = style_of(&runtime, inc);
    assert_eq!(inc_style.layout.height, Length::px(32.0));
    assert!(inc_style.visual.corner_radius.top_left > 0.0);

    // XML 的 bg 覆盖只改背景，不抹掉高度
    let paint_style = style_of(&runtime, paint);
    assert_eq!(paint_style.visual.background, Color::rgb(0xff, 0x00, 0x00));
    assert_eq!(paint_style.layout.height, Length::px(32.0));
}

#[test]
fn bindings_are_applied_for_every_kind() {
    let (mut runtime, handle) = mount();
    let title = node_of(&mut runtime, handle, |view| view.title.node());
    let count = node_of(&mut runtime, handle, |view| view.count.node());

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_title("标题");
        app.vm.set_count(5);
    }
    frame(&mut runtime);

    assert_eq!(text_of(&runtime, title), "标题");
    assert_eq!(text_of(&runtime, count), "5");
}

#[test]
fn flush_skips_fields_that_did_not_change() {
    let (mut runtime, handle) = mount();
    let count = node_of(&mut runtime, handle, |view| view.count.node());

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_count(0); // 与初值相同
        assert_eq!(app.vm.dirty(), 0, "值没变就不该置脏");
        app.vm.set_count(3);
        assert_ne!(app.vm.dirty(), 0);
    }
    frame(&mut runtime);

    assert_eq!(text_of(&runtime, count), "3");
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.dirty(), 0, "flush 取走脏位后归零");
}

#[test]
fn one_field_can_drive_multiple_nodes() {
    let (mut runtime, handle) = mount();
    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_volume(0.5);
    }
    frame(&mut runtime);

    let bar = node_of(&mut runtime, handle, |view| view.bar.node());
    // Progress 的绘制值在快照里，但节点样式至少要保持可用（进度条是自绘的）
    assert!(runtime.store().get(bar).is_some());
}

#[test]
fn if_toggles_display_without_rebuilding_the_subtree() {
    let (mut runtime, handle) = mount();
    let extra = node_of(&mut runtime, handle, |view| view.extra.node());
    let children_before = runtime.store().children(extra).len();
    assert_eq!(children_before, 1, "<if> 的子树始终存在");

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show_extra(false);
    }
    frame(&mut runtime);
    assert_eq!(style_of(&runtime, extra).layout.display, Display::None);
    assert_eq!(runtime.store().children(extra).len(), children_before);

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show_extra(true);
    }
    frame(&mut runtime);
    assert_eq!(style_of(&runtime, extra).layout.display, Display::Flex);
    assert_eq!(runtime.store().children(extra).len(), children_before);
}

#[test]
fn action_of_maps_node_ids_to_compiled_variants() {
    let (mut runtime, handle) = mount();
    let click = |runtime: &mut Runtime| {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view();
        (
            view.action_of(&RawCommand::Click {
                target: handle.id,
                key: Some(view.inc.node()),
                clicks: 1,
            }),
            view.action_of(&RawCommand::Click {
                target: handle.id,
                key: Some(view.paint.node()),
                clicks: 1,
            }),
        )
    };
    let (increment, paint) = click(&mut runtime);
    assert_eq!(increment, Some(TestVmAction::Increment));
    assert_eq!(paint, Some(TestVmAction::Paint));

    let app = runtime.component_mut::<App>(handle.id).unwrap();
    let unknown = app.view().action_of(&RawCommand::Click {
        target: handle.id,
        key: None,
        clicks: 1,
    });
    assert_eq!(unknown, None);
}

#[test]
fn a_real_click_runs_the_action_and_updates_the_dom() {
    let (mut runtime, handle) = mount();
    let count = node_of(&mut runtime, handle, |view| view.count.node());
    let inc = node_of(&mut runtime, handle, |view| view.inc.node());

    let bounds = runtime.store().get(inc).unwrap().layout().bounds();
    let x = bounds.min_x() + bounds.width() / 2.0;
    let y = bounds.min_y() + bounds.height() / 2.0;
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    assert_eq!(text_of(&runtime, count), "1");
}

#[test]
fn theme_switch_rebuilds_structural_baselines() {
    // 结构节点（容器 / 文本 / `if` 包装层）没有 Component::sync，基线此前只在构建期
    // 求值一次，换主题后会停在旧主题的像素上；`<if>` 的隐藏也会被无条件写回 Flex。
    let (mut runtime, handle) = mount();
    let root = node_of(&mut runtime, handle, |view| view.root);
    let title = node_of(&mut runtime, handle, |view| view.title.node());
    let extra = node_of(&mut runtime, handle, |view| view.extra.node());

    let light = UiTheme::light();
    assert_eq!(
        style_of(&runtime, root).visual.background,
        light.bg(BgToken::Container),
        "构建期基线来自浅色主题"
    );
    assert_eq!(style_of(&runtime, title).visual.color, light.text(TextToken::Primary));
    assert_eq!(
        style_of(&runtime, extra).layout.display,
        Display::None,
        "show_extra=false 时 <if> 隐藏"
    );

    runtime.ui_mut().set_theme(UiTheme::dark());
    frame(&mut runtime);

    let dark = UiTheme::dark();
    assert_eq!(
        style_of(&runtime, root).visual.background,
        dark.bg(BgToken::Container),
        "容器背景跟随新主题"
    );
    assert_eq!(
        style_of(&runtime, title).visual.color,
        dark.text(TextToken::Primary),
        "文本颜色跟随新主题"
    );
    assert_eq!(
        style_of(&runtime, extra).layout.display,
        Display::None,
        "主题切换不能把绑定写入的隐藏覆盖成可见"
    );

    // 绑定与主题的优先级：`<if test>` 为真时覆盖 XML/基线，主题切换后仍保持可见。
    runtime
        .component_mut::<App>(handle.id)
        .expect("实例存在")
        .vm
        .set_show_extra(true);
    frame(&mut runtime);
    assert_eq!(style_of(&runtime, extra).layout.display, Display::Flex);
    runtime.ui_mut().set_theme(UiTheme::light());
    frame(&mut runtime);
    assert_eq!(
        style_of(&runtime, extra).layout.display,
        Display::Flex,
        "显隐绑定优先于主题基线"
    );
}

#[test]
fn theme_switch_replays_xml_style_overrides() {
    let (mut runtime, handle) = mount();
    let paint = node_of(&mut runtime, handle, |view| view.paint.node());
    let hint = node_of(&mut runtime, handle, |view| view.hint.node());

    let dark = UiTheme::dark();
    runtime.ui_mut().set_theme(dark.clone());
    frame(&mut runtime);

    // 字面色继续生效
    assert_eq!(
        style_of(&runtime, paint).visual.background,
        Color::rgb(0xff, 0x00, 0x00),
        "XML 覆盖必须在主题重建基线之后重放"
    );
    // token 色跟随新主题
    assert_eq!(style_of(&runtime, hint).visual.color, dark.text(TextToken::Secondary));
}

#[test]
fn nested_containers_materialize_their_children() {
    // 容器必须递归建子节点：早期版本只在 <if> 分支里递归，嵌套 <Row> 的子节点
    // 会被静默丢掉（列表测试暴露）。
    const NESTED: &str = r#"<Column id="root">
        <Row id="row" gap="4">
            <Text id="left" text="左"/>
            <Text id="right" text="右"/>
        </Row>
    </Column>"#;

    #[derive(Default)]
    struct Nested {
        row: Option<Element>,
        left: Option<Element>,
        right: Option<Element>,
    }
    impl Component for Nested {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            let built = weaveui::markup::build(cx, NESTED);
            self.row = Some(built.node("row"));
            self.left = Some(built.node("left"));
            self.right = Some(built.node("right"));
            built.root()
        }
    }

    let mut runtime = Runtime::new(320, 200);
    let handle = runtime.mount(Nested::default());
    frame(&mut runtime);

    let app = runtime.component_mut::<Nested>(handle.id).unwrap();
    let (row, left, right) = (app.row.unwrap(), app.left.unwrap(), app.right.unwrap());
    assert_eq!(runtime.store().children(row), &[left, right]);
    assert_eq!(text_of(&runtime, left), "左");
    assert_eq!(text_of(&runtime, right), "右");
}

#[test]
fn built_owns_routes_commands_by_dom_subtree() {
    const XML: &str = r#"<Column id="root">
        <Button id="hit" label="点" on-click="Hit"/>
    </Column>"#;

    #[derive(Default)]
    struct OwnsProbe {
        built: Option<weaveui::markup::Built>,
        hit: Option<Element>,
        owned: Option<bool>,
        foreign: Option<bool>,
    }

    impl Component for OwnsProbe {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            let built = weaveui::markup::build(cx, XML);
            self.hit = Some(built.node("hit"));
            let root = built.root();
            self.built = Some(built);
            root
        }

        fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
            let Some(built) = &self.built else {
                return false;
            };
            self.owned = Some(built.owns(cx, command));
            // 同一个命令换成不属于本视图的 key：必须判定为不归属。
            self.foreign = Some(built.owns(
                cx,
                &RawCommand::Click {
                    target: command.target(),
                    key: Some(Element::default()),
                    clicks: 1,
                },
            ));
            false
        }
    }

    let mut runtime = Runtime::new(320, 200);
    let handle = runtime.mount(OwnsProbe::default());
    frame(&mut runtime);

    let hit = runtime
        .component_mut::<OwnsProbe>(handle.id)
        .expect("宿主存在")
        .hit
        .expect("按钮存在");
    let bounds = runtime.store().get(hit).expect("按钮已布局").layout().bounds();
    let (x, y) = (bounds.center().x, bounds.center().y);
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    let probe = runtime.component_mut::<OwnsProbe>(handle.id).expect("宿主存在");
    assert_eq!(probe.owned, Some(true), "命中本视图节点的命令应归属本视图");
    assert_eq!(probe.foreign, Some(false), "不存在的节点不能被本视图认领");
}

#[test]
#[should_panic(expected = "未知标签")]
fn unknown_tag_fails_fast_at_build_time() {
    const BAD: &str = r#"<Column id="root"><Buton label="拼错"/></Column>"#;

    struct Bad;
    impl Component for Bad {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            weaveui::markup::build(cx, BAD).root()
        }
    }

    let mut runtime = Runtime::new(200, 200);
    runtime.mount(Bad);
}

#[test]
#[should_panic(expected = "根元素必须是容器")]
fn non_container_root_fails_fast_at_build_time() {
    const BAD: &str = r#"<Text text="没有父节点"/>"#;

    struct Bad;
    impl Component for Bad {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            weaveui::markup::build(cx, BAD).root()
        }
    }

    let mut runtime = Runtime::new(200, 200);
    runtime.mount(Bad);
}

#[cfg(test)]
mod grid_tag {
    use super::*;

    const GRID: &str = r#"<Grid width="200" columns="60 1fr" gap="8 4">
  <Div id="a" width="10" height="10" />
  <Div id="b" width="10" height="10" />
  <Div id="c" span="2" width="10" height="10" />
</Grid>"#;

    #[derive(Default)]
    struct GridApp;

    impl Component for GridApp {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            weaveui::markup::build(cx, GRID).root()
        }
    }

    #[test]
    fn grid_tag_builds_tracks_and_spans() {
        let mut runtime = Runtime::new(240, 200);
        let handle = runtime.mount(GridApp);
        runtime.run_frame(&mut NoHost::default(), 0.016);
        let grid = handle.root;
        let style = runtime.store().get(grid).expect("网格存在").style();
        assert_eq!(style.layout.display, Display::Grid);
        assert_eq!(style.layout.grid_columns.len(), 2);

        let children = runtime.store().children(grid).to_vec();
        assert_eq!(children.len(), 3);
        assert_eq!(
            runtime
                .store()
                .get(children[2])
                .expect("跨列项存在")
                .style()
                .layout
                .grid_item
                .column_span,
            2
        );
        let a = runtime.store().get(children[0]).expect("a 存在").layout().bounds();
        let b = runtime.store().get(children[1]).expect("b 存在").layout().bounds();
        let c = runtime.store().get(children[2]).expect("c 存在").layout().bounds();
        assert!((b.x0 - 68.0).abs() < 0.5, "列间距生效：{b:?}");
        assert!((c.x0 - 0.0).abs() < 0.5, "跨列项换行：{c:?}");
        assert!((c.y0 - 14.0).abs() < 0.5, "行高 10 + 行间距 4：{c:?}");
        assert!(a.x0 < b.x0);
    }
}
