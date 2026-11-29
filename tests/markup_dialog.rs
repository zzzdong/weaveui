//! `<Dialog>` 浮层绑定的集成测试：按 `open` 开合、面板绑定重放、Esc 关闭、内容点击。

#![cfg(feature = "markup")]

use weaveui::dom::{Element, EventFlow, NodeData, RawCommand, UiEvent};
use weaveui::markup::CommandFlow;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::view_model;
use weaveui::widget::{BgToken, Component, Ctx, UiTheme, WidgetHandle};

#[view_model(file = "tests/ui/dialog.xml")]
#[derive(Default)]
struct DialogVm {
    status: String,
    show: bool,
    question: String,
}

#[derive(Default)]
struct App {
    vm: DialogVm,
    view: Option<DialogVmView>,
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let view = DialogVmView::build(cx, &self.vm);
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
            DialogVmAction::Open => {
                self.vm.set_question("确定要提交吗？");
                self.vm.set_show(true);
            }
            DialogVmAction::Confirm => {
                self.vm.set_status("已确定");
                self.vm.set_show(false);
            }
            DialogVmAction::Close => {
                self.vm.set_status("已取消");
                self.vm.set_show(false);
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
    let mut runtime = Runtime::new(460, 640);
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

fn dialog(runtime: &mut Runtime, handle: WidgetHandle) -> Option<&DialogVmConfirmDialog> {
    runtime
        .component_mut::<App>(handle.id)
        .unwrap()
        .view
        .as_ref()
        .unwrap()
        .confirm
        .as_ref()
}

#[test]
fn open_binding_builds_the_overlay_and_close_drops_it() {
    let (mut runtime, handle) = mount();
    assert!(runtime.store().overlays().is_empty(), "初始不打开");
    assert!(dialog(&mut runtime, handle).is_none());

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show(true);
    }
    frame(&mut runtime);
    assert_eq!(runtime.store().overlays().len(), 1);
    let panel_root = {
        let dlg = dialog(&mut runtime, handle).expect("浮层视图");
        dlg.root()
    };

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show(false);
    }
    frame(&mut runtime);
    assert!(runtime.store().overlays().is_empty(), "关闭后浮层出栈");
    assert!(dialog(&mut runtime, handle).is_none());
    assert!(runtime.store().get(panel_root).is_none(), "面板子树整体回收");
}

#[test]
fn the_panel_gets_a_card_background_by_default() {
    let (mut runtime, handle) = mount();
    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show(true);
    }
    frame(&mut runtime);

    let panel = {
        let dlg = dialog(&mut runtime, handle).expect("浮层视图");
        dlg.panel()
    };
    let style = runtime.store().get(panel).expect("面板存在").style();
    let theme = UiTheme::light();

    // 没有这层默认样式，对话框内容会直接浮在遮罩上（看起来"背景透明"）。
    assert_eq!(style.visual.background, theme.bg(BgToken::Container));
    assert!(style.visual.background.a > 0, "面板底色不能是全透明");
    assert!(
        style.visual.corner_radius.top_left > 0.0,
        "面板默认带圆角：{:?}",
        style.visual.corner_radius
    );
    assert!(style.visual.shadow.is_some(), "面板默认带投影");
    assert!(style.layout.min_width.is_defined(), "面板默认有最小宽度");
    // 用户在 <Dialog padding="8"> 上写的值覆盖默认的 24
    assert_eq!(style.layout.padding.left, 8.0);
}

#[test]
fn dialog_content_follows_the_vm_while_open() {
    let (mut runtime, handle) = mount();
    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show(true);
        app.vm.set_question("第一版");
    }
    frame(&mut runtime);

    let question = {
        let dlg = dialog(&mut runtime, handle).expect("浮层视图");
        dlg.question.node()
    };
    assert_eq!(text_of(&runtime, question), "第一版");

    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_question("第二版");
    }
    frame(&mut runtime);
    assert_eq!(text_of(&runtime, question), "第二版", "面板绑定在打开期间重放");
}

#[test]
fn confirm_button_closes_through_the_action() {
    let (mut runtime, handle) = mount();
    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show(true);
    }
    frame(&mut runtime);

    let ok = {
        let dlg = dialog(&mut runtime, handle).expect("浮层视图");
        dlg.ok.node()
    };
    let bounds = runtime.store().get(ok).expect("按钮已布局").layout().bounds();
    let (x, y) = (
        bounds.min_x() + bounds.width() / 2.0,
        bounds.min_y() + bounds.height() / 2.0,
    );
    runtime.pointer_down(x, y);
    frame(&mut runtime);
    runtime.pointer_up(x, y);
    frame(&mut runtime);

    assert!(runtime.store().overlays().is_empty(), "点确定后浮层关闭");
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.status, "已确定");
}

#[test]
fn escape_maps_to_the_on_dismiss_action() {
    let (mut runtime, handle) = mount();
    {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.vm.set_show(true);
    }
    frame(&mut runtime);
    assert_eq!(runtime.store().overlays().len(), 1);

    runtime.key("Escape", None, false, false);
    frame(&mut runtime);

    assert!(runtime.store().overlays().is_empty(), "Esc 走 dismiss 策略");
    let app = runtime.component_mut::<App>(handle.id).unwrap();
    assert_eq!(app.vm.status, "已取消");
    assert!(!app.vm.show);
}

#[test]
fn dialog_is_not_materialized_in_the_main_tree() {
    let (mut runtime, handle) = mount();
    // 关闭状态下主树里没有面板节点，只有一个占位也没有
    let root = {
        let app = runtime.component_mut::<App>(handle.id).unwrap();
        app.view.as_ref().unwrap().root
    };
    let texts: Vec<String> = runtime
        .store()
        .children(root)
        .iter()
        .filter_map(|node| match runtime.store().get(*node)?.data() {
            NodeData::Text { content, .. } => Some(content.to_string()),
            _ => None,
        })
        .collect();
    assert!(!texts.iter().any(|text| text.contains("确定要提交")), "{texts:?}");
}
