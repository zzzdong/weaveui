//! 自适应尺寸：XML 不写死宽度时，根节点跟随视口；窗口 resize 后重新排布。

#![cfg(feature = "markup")]

use weaveui::dom::{AlignItems, Element, EventFlow, FlexDirection, UiEvent};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::{Component, Ctx, WidgetHandle};

#[view_model(file = "tests/ui/responsive.xml")]
#[derive(Default)]
struct ResizeVm {}

#[derive(Default)]
struct App {
    vm: ResizeVm,
    view: Option<ResizeVmView>,
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let view = ResizeVmView::build(cx, &self.vm);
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
}

fn mount(width: u32, height: u32) -> (Runtime, WidgetHandle) {
    let mut runtime = Runtime::new(width, height);
    let handle = runtime.mount(App::default());
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
    (runtime, handle)
}

fn frame(runtime: &mut Runtime) {
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
}

fn size_of(runtime: &Runtime, node: Element) -> (f64, f64) {
    let bounds = runtime.store().get(node).expect("节点存在").layout().bounds();
    (bounds.width(), bounds.height())
}

#[test]
fn the_root_stretches_to_the_viewport() {
    let (mut runtime, handle) = mount(400, 600);
    let (root, scroll, title) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.root, view.scroll.node(), view.title.node())
    };

    let (root_w, root_h) = size_of(&runtime, root);
    assert_eq!((root_w, root_h), (400.0, 600.0), "根节点跟随视口");

    // Scroll 是 grow=1 的那一项：吃掉标题之后的剩余高度
    let (_, scroll_h) = size_of(&runtime, scroll);
    let (_, title_h) = size_of(&runtime, title);
    // padding 上下各 16 + gap 8
    assert!(
        (scroll_h - (600.0 - 32.0 - 8.0 - title_h)).abs() < 0.5,
        "剩余高度应给 Scroll：{scroll_h} (title {title_h})"
    );
}

#[test]
fn nested_containers_share_the_root_container_baseline() {
    let (mut runtime, handle) = mount(400, 600);
    let (root, scroll, body) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.root, view.scroll.node(), view.body.node())
    };

    let layout = |node| *runtime.store().get(node).expect("节点存在").layout_style();
    let (root_layout, body_layout, scroll_layout) = (layout(root), layout(body), layout(scroll));

    // 根 `<Column>` 与嵌套 `<Column>` 必须落在同一份基线上：方向 + `align-items: stretch`。
    assert_eq!(root_layout.direction, FlexDirection::Column);
    assert_eq!(body_layout.direction, FlexDirection::Column);
    assert_eq!(root_layout.align_items, AlignItems::Stretch);
    assert_eq!(body_layout.align_items, AlignItems::Stretch);
    assert_eq!(scroll_layout.align_items, AlignItems::Stretch);
}

#[test]
fn resizing_the_window_relayouts_the_tree() {
    let (mut runtime, handle) = mount(400, 600);
    let (root, scroll) = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        let view = app.view.as_ref().unwrap();
        (view.root, view.scroll.node())
    };
    let (sw0, sh0) = size_of(&runtime, scroll);

    runtime.resize(720, 320);
    frame(&mut runtime);

    let root_size = size_of(&runtime, root);
    let (sw1, sh1) = size_of(&runtime, scroll);
    assert_eq!(root_size, (720.0, 320.0), "根跟随新视口");
    assert!(sh1 < sh0, "窗口变矮后 Scroll 变矮：{sh0} → {sh1}");
    assert_eq!(sw1, 720.0 - 32.0, "宽度跟随（scroll ({sw0},{sh0}) → ({sw1},{sh1})）");
}
