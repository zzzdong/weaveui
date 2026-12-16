//! 事件路由、按钮视觉态、定时器、悬停与焦点 / 失焦。

#![allow(unused_imports)]

mod common;

use common::*;
use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::*;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::*;
#[derive(Default)]
struct EventButtonHost {
    root: Element,
    button: Option<Button>,
    other_enters: usize,
}

impl Component for EventButtonHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.width = Length::px(200.0);
        layout.height = Length::px(80.0);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
        self.button = Some(Button::build(cx, self.root, "事件按钮"));
        self.root
    }

    fn on(&mut self, event: &UiEvent, _cx: &mut Ctx<'_>) -> EventFlow {
        if matches!(event.kind, UiEventKind::PointerEnter { .. }) {
            self.other_enters += 1;
        }
        EventFlow::Pass
    }
}

#[test]
fn routed_pointer_events_drive_button_style() {
    let mut runtime = Runtime::new(240, 120);
    let host = runtime.mount(EventButtonHost::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let button_root = runtime
        .component_mut::<EventButtonHost>(host.id)
        .expect("宿主存在")
        .button
        .as_ref()
        .expect("按钮存在")
        .root;
    let background = |runtime: &Runtime| {
        runtime
            .store()
            .get(button_root)
            .expect("按钮节点存在")
            .style()
            .visual
            .background
    };
    let base = background(&runtime);

    let center = runtime
        .store()
        .get(button_root)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    let hovered = background(&runtime);
    assert_ne!(hovered, base, "PointerEnter 应让按钮写入 hover 样式");
    assert_eq!(
        runtime
            .component_mut::<EventButtonHost>(host.id)
            .expect("宿主存在")
            .other_enters,
        1,
        "按钮写视觉态后仍把事件放行给宿主"
    );

    runtime.pointer_down(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    let pressed = background(&runtime);
    assert_ne!(pressed, hovered, "PointerDown 应让按钮写入 pressed 样式");

    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(background(&runtime), hovered, "PointerUp 应回到 hover 样式");

    runtime.pointer_move(190.0, 70.0);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(background(&runtime), base, "PointerLeave 应回到默认样式");
}

#[derive(Default)]
struct ButtonMessageHost {
    root: Element,
    button: Option<Button>,
    clicks: usize,
}

impl Component for ButtonMessageHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        let layout = LayoutStyle {
            width: Length::px(200.0),
            height: Length::px(80.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(self.root, layout);
        self.button = Some(Button::build(cx, self.root, "初始"));
        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        let Some(button) = self.button.as_ref() else {
            return false;
        };
        if *key != button.root {
            return false;
        }
        self.clicks += 1;
        button.set_label(cx, "已保存");
        true
    }
}

#[test]
fn button_click_bubbles_to_host_and_label_message_applies() {
    let mut runtime = Runtime::new(240, 120);
    let host = runtime.mount(ButtonMessageHost::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let button_root = runtime
        .component_mut::<ButtonMessageHost>(host.id)
        .expect("宿主存在")
        .button
        .as_ref()
        .expect("按钮存在")
        .root;
    let center = runtime
        .store()
        .get(button_root)
        .expect("按钮节点存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);

    let host_state = runtime.component_mut::<ButtonMessageHost>(host.id).expect("宿主存在");
    assert_eq!(host_state.clicks, 1, "Click 应沿逻辑树冒泡到宿主");
    let label = runtime.store().children(button_root)[0];
    let text = match runtime.store().get(label).expect("标签节点存在").data() {
        NodeData::Text { content, .. } => content.clone(),
        other => panic!("按钮标签应为文本，实际是 {other:?}"),
    };
    assert_eq!(&*text, "已保存", "set_label 应在批末应用到控件实例");
}

#[test]
fn button_theme_sync_is_automatic() {
    let mut runtime = Runtime::new(240, 120);
    let host = runtime.mount(ButtonMessageHost::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);
    let button_root = runtime
        .component_mut::<ButtonMessageHost>(host.id)
        .expect("宿主存在")
        .button
        .as_ref()
        .expect("按钮存在")
        .root;
    let light = runtime
        .store()
        .get(button_root)
        .expect("按钮节点存在")
        .style()
        .visual
        .background;
    runtime.ui_mut().set_theme(weaveui::widget::UiTheme::dark());
    runtime.run_frame(&mut no_host, 0.016);
    let dark = runtime
        .store()
        .get(button_root)
        .expect("按钮节点存在")
        .style()
        .visual
        .background;
    assert_ne!(light, dark, "宿主 sync 为空时，Button 实例仍应随主题重写样式");
}

#[derive(Default)]
struct TimerChild {
    fired: bool,
}

impl Component for TimerChild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.wake_in(0.0, 7);
        root
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Timer { tag, .. } = command else {
            return false;
        };
        if *tag != 7 {
            return false;
        }
        self.fired = true;
        true
    }
}

#[derive(Default)]
struct TimerHost {
    root: Element,
    child: Option<WidgetHandle>,
}

impl Component for TimerHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        self.child = Some(cx.mount(self.root, TimerChild::default()));
        self.root
    }
}

#[test]
fn nested_widget_timer_returns_to_the_requesting_instance() {
    let mut runtime = Runtime::new(120, 80);
    let host = runtime.mount(TimerHost::default());
    let child = runtime
        .component_mut::<TimerHost>(host.id)
        .expect("宿主存在")
        .child
        .expect("子实例存在");
    let mut no_host = NoHost::default();
    for _ in 0..3 {
        runtime.run_frame(&mut no_host, 0.016);
    }
    assert!(
        runtime.component_mut::<TimerChild>(child.id).expect("子实例存在").fired,
        "子实例 build 期登记的定时器应回到子实例"
    );
}

#[derive(Default)]
struct BubbleHost {
    root: Element,
    inner: Element,
    enters: usize,
}

impl Component for BubbleHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        let mut root_layout = LayoutStyle::default();
        let root_visual = VisualStyle::default();
        root_layout.width = Length::px(200.0);
        root_layout.height = Length::px(120.0);
        cx.set_layout(self.root, root_layout);
        cx.set_visual(self.root, root_visual);
        self.inner = cx.create_child(self.root, NodeData::Div);
        let mut inner_layout = LayoutStyle::default();
        let inner_visual = VisualStyle::default();
        inner_layout.width = Length::px(60.0);
        inner_layout.height = Length::px(40.0);
        cx.set_layout(self.inner, inner_layout);
        cx.set_visual(self.inner, inner_visual);
        self.root
    }

    fn on(&mut self, event: &UiEvent, _cx: &mut Ctx<'_>) -> EventFlow {
        if matches!(event.kind, UiEventKind::PointerEnter { .. }) {
            self.enters += 1;
            return EventFlow::Handled;
        }
        EventFlow::Pass
    }
}

#[test]
fn routed_event_is_delivered_once_per_widget() {
    let mut runtime = Runtime::new(240, 160);
    let host = runtime.mount(BubbleHost::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let inner = runtime.component_mut::<BubbleHost>(host.id).expect("宿主存在").inner;
    let center = runtime
        .store()
        .get(inner)
        .expect("内层节点存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);

    assert_eq!(
        runtime.component_mut::<BubbleHost>(host.id).expect("宿主存在").enters,
        1,
        "同一 Component 拥有多个祖先节点时只收一次事件"
    );
}

#[derive(Default)]
struct MigratedControlsHost {
    root: Element,
    field: Option<Input>,
    switch: Option<Switch>,
    tabs: Option<Tabs>,
    checkbox: Option<Checkbox>,
    radios: Option<RadioGroup>,
    list: Option<List>,
    tree: Option<Tree>,
    select: Option<Select>,
    number: Option<InputNumber>,
    /// 每次 `PointerEnter` 的命中节点，用来钉住"同一 Component 内换子项也收事件"。
    seen_enters: Vec<Element>,
}

impl Component for MigratedControlsHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.width = Length::px(300.0);
        layout.padding = weaveui::geom::Edges::all(8.0);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
        self.field = Some(Input::build(cx, self.root, "名称"));
        self.switch = Some(Switch::build(cx, self.root, false));
        self.tabs = Some(Tabs::build(cx, self.root, &["甲", "乙"], 0, TabsTheme::Normal));
        self.checkbox = Some(Checkbox::build(cx, self.root, "勾选", false));
        self.radios = Some(RadioGroup::build(cx, self.root, &["一", "二"], 0));
        self.list = Some(List::build(cx, self.root, &["A", "B"], None));
        self.tree = Some(Tree::build(cx, self.root, vec![TreeNode::leaf(1, "根")]));
        self.select = Some(Select::build(cx, self.root, &["x", "y"], None));
        self.number = Some(InputNumber::build(cx, self.root, 1.0, 0.0, 10.0, 1.0));
        self.root
    }

    fn on(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if matches!(event.kind, UiEventKind::PointerEnter { .. }) {
            self.seen_enters.push(event.target);
        }
        let _ = cx;
        EventFlow::Pass
    }

    fn sync(&mut self, _cx: &mut Ctx<'_>) {}
}

#[test]
fn migrated_controls_write_hover_styles_from_events() {
    let mut runtime = Runtime::new(360, 320);
    let host = runtime.mount(MigratedControlsHost::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    // (控件名, 样式探针节点, 取该控件"悬停敏感"的样式值)
    type Probe = (&'static str, Element, fn(&Style) -> weaveui::geom::Color);
    let probes: Vec<Probe> = {
        let widget = runtime
            .component_mut::<MigratedControlsHost>(host.id)
            .expect("宿主存在");
        vec![
            ("Input", widget.field.as_ref().expect("输入框存在").root, |style| {
                style.visual.border_color
            }),
            ("Switch", widget.switch.as_ref().expect("开关存在").root, |style| {
                style.visual.background
            }),
            (
                "Tabs",
                widget
                    .tabs
                    .as_ref()
                    .expect("选项卡存在")
                    .row_root(1)
                    .expect("第二项存在"),
                // TDesign：hover 只换标签底色，文字色保持 Secondary。
                |style| style.visual.background,
            ),
            (
                "Checkbox",
                widget.checkbox.as_ref().expect("复选框存在").box_root(),
                |style| style.visual.border_color,
            ),
            (
                // 选中行的圆环本来就是主题色，悬停敏感的是未选中行。
                "RadioGroup",
                widget
                    .radios
                    .as_ref()
                    .expect("单选组存在")
                    .ring_root(1)
                    .expect("次行圆环存在"),
                |style| style.visual.border_color,
            ),
            (
                "List",
                widget.list.as_ref().expect("列表存在").row_root(0).expect("首行存在"),
                |style| style.visual.background,
            ),
            (
                "Tree",
                widget.tree.as_ref().expect("树存在").row_of(1).expect("首行存在"),
                |style| style.visual.background,
            ),
            ("Select", widget.select.as_ref().expect("下拉存在").root, |style| {
                style.visual.border_color
            }),
            (
                "InputNumber",
                widget.number.as_ref().expect("数字框存在").inc_root(),
                |style| style.visual.border_color,
            ),
        ]
    };

    let style_of = |runtime: &Runtime, node: Element| {
        let node = runtime.store().get(node).expect("节点存在");
        Style {
            layout: *node.layout_style(),
            visual: node.visual().clone(),
        }
    };
    let center_of =
        |runtime: &Runtime, node: Element| runtime.store().get(node).expect("节点存在").layout().bounds().center();

    for (name, node, probe) in probes {
        let base = probe(&style_of(&runtime, node));
        let center = center_of(&runtime, node);
        runtime.pointer_move(center.x, center.y);
        runtime.run_frame(&mut no_host, 0.016);
        let hovered = probe(&style_of(&runtime, node));
        assert_ne!(hovered, base, "{name} 应在 PointerEnter 后写 hover 样式");

        runtime.pointer_move(1.0, 1.0);
        runtime.run_frame(&mut no_host, 0.016);
        assert_eq!(
            probe(&style_of(&runtime, node)),
            base,
            "{name} 应在 PointerLeave 后回到默认样式"
        );
    }
}

#[test]
fn row_hover_moves_with_the_pointer_within_one_widget() {
    let mut runtime = Runtime::new(360, 320);
    let host = runtime.mount(MigratedControlsHost::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let (row_a, row_b) = {
        let widget = runtime
            .component_mut::<MigratedControlsHost>(host.id)
            .expect("宿主存在");
        let list = widget.list.as_ref().expect("列表存在");
        (list.row_root(0).expect("首行存在"), list.row_root(1).expect("次行存在"))
    };
    let style_of = |runtime: &Runtime, node: Element| {
        let node = runtime.store().get(node).expect("节点存在");
        Style {
            layout: *node.layout_style(),
            visual: node.visual().clone(),
        }
    };
    let center_of =
        |runtime: &Runtime, node: Element| runtime.store().get(node).expect("节点存在").layout().bounds().center();

    let center = center_of(&runtime, row_a);
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_ne!(
        style_of(&runtime, row_a).visual.background,
        weaveui::geom::Color::TRANSPARENT,
        "首行应获得悬停样式"
    );

    let center = center_of(&runtime, row_b);
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        style_of(&runtime, row_a).visual.background,
        weaveui::geom::Color::TRANSPARENT,
        "旧悬停行应回到默认样式"
    );
    assert_ne!(
        style_of(&runtime, row_b).visual.background,
        weaveui::geom::Color::TRANSPARENT,
        "新行应获得悬停样式"
    );

    // 同一 Component 内换子项：两次 Enter 都必须送达，target 是各自的命中节点。
    let widget = runtime
        .component_mut::<MigratedControlsHost>(host.id)
        .expect("宿主存在");
    assert!(
        widget.seen_enters.contains(&row_a) && widget.seen_enters.contains(&row_b),
        "同一 Component 内换行时控件仍要收到两行的 Enter（不是只收一次）：{:?}",
        widget.seen_enters
    );
}

#[test]
fn edit_actions_reach_the_focused_input() {
    let mut runtime = Runtime::new(220, 120);
    let id = runtime.mount(Form::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let field = runtime.component_mut::<Form>(id).expect("实例存在").field;
    let center = runtime
        .store()
        .get(field)
        .expect("输入框存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);

    runtime.edit(weaveui::dom::EditAction::Replace("abc".into()));
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some("abc"),
        "Replace 应写入焦点输入框"
    );

    runtime.edit(weaveui::dom::EditAction::SelectAll);
    runtime.run_frame(&mut no_host, 0.016);
    runtime.edit(weaveui::dom::EditAction::Replace("xyz".into()));
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some("xyz"),
        "选中后 Replace 应替换全部内容"
    );

    runtime.blur();
    runtime.run_frame(&mut no_host, 0.016);
    runtime.edit(weaveui::dom::EditAction::Replace("nope".into()));
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some("xyz"),
        "没有焦点时编辑动作应被忽略"
    );
}

#[derive(Default)]
struct PopupMenuItemHost {
    menu: Option<MenuItem>,
    picked: Option<usize>,
    /// 右键打开前先禁用的项（测试用）。
    disabled: Option<usize>,
}

impl Component for PopupMenuItemHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.width = Length::px(300.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.menu = Some(MenuItem::build(cx, root, "操作", &["剪切", "复制", "粘贴"]));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::ContextClick { x, y, .. } = command
            && let Some(menu) = &self.menu
        {
            if let Some(index) = self.disabled {
                menu.set_item_enabled(cx, index, false);
            }
            menu.open_at(cx, *x, *y);
            return true;
        }
        false
    }

    fn on_child_action(
        &mut self,
        _from: weaveui::dom::WidgetId,
        action: &mut dyn std::any::Any,
        _cx: &mut Ctx<'_>,
    ) -> bool {
        let Some(MenuItemAction::Selected(index)) = action.downcast_ref::<MenuItemAction>() else {
            return false;
        };
        self.picked = Some(*index);
        true
    }
}

#[test]
fn popup_menu_opens_selects_and_dismisses() {
    let mut runtime = Runtime::new(300, 240);
    let id = runtime.mount(PopupMenuItemHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    assert!(runtime.store().overlays().is_empty());

    // 点触发器：锚定浮层展开，三项都是真实节点。
    let trigger = runtime
        .component_mut::<PopupMenuItemHost>(id)
        .unwrap()
        .menu
        .as_ref()
        .unwrap()
        .root;
    let center = runtime
        .store()
        .get(trigger)
        .expect("触发器存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1);
    assert!(matches!(
        runtime.store().overlays()[0].spec.placement,
        Placement::Anchored { .. }
    ));

    // 悬停第二项：菜单项自己写 hover 背景。
    let item = runtime
        .component_mut::<PopupMenuItemHost>(id)
        .unwrap()
        .menu
        .as_ref()
        .unwrap()
        .item_root(1)
        .expect("第二项存在");
    let background =
        |runtime: &Runtime, node: Element| runtime.store().get(node).expect("节点存在").style().visual.background;
    let base = background(&runtime, item);
    let center = runtime
        .store()
        .get(item)
        .expect("菜单项存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_ne!(background(&runtime, item), base, "PointerEnter 应写入菜单项悬停背景");

    // 点第二项：宿主收到 Selected(1)，菜单自动收起。
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(runtime.component_mut::<PopupMenuItemHost>(id).unwrap().picked, Some(1));
    assert!(runtime.store().overlays().is_empty());

    // 右键：在指针位置打开菜单（Placement::At）。
    runtime.secondary_down(280.0, 30.0);
    runtime.secondary_up(280.0, 30.0);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1);
    assert_eq!(
        runtime.store().overlays()[0].spec.placement,
        Placement::At { x: 280.0, y: 30.0 }
    );

    // 点外部：浮层关闭请求让菜单收起，不改选中项。
    runtime.pointer_down(4.0, 232.0);
    runtime.pointer_up(4.0, 232.0);
    runtime.run_frame(&mut no_host, 0.016);
    assert!(runtime.store().overlays().is_empty());
    assert_eq!(runtime.component_mut::<PopupMenuItemHost>(id).unwrap().picked, Some(1));
}

#[test]
fn disabled_menu_item_ignores_hover_and_clicks() {
    let mut runtime = Runtime::new(300, 240);
    let id = runtime.mount(PopupMenuItemHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    runtime.component_mut::<PopupMenuItemHost>(id).unwrap().disabled = Some(1);
    runtime.secondary_down(280.0, 30.0);
    runtime.secondary_up(280.0, 30.0);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1);

    let item = runtime
        .component_mut::<PopupMenuItemHost>(id)
        .unwrap()
        .menu
        .as_ref()
        .unwrap()
        .item_root(1)
        .expect("第二项存在");
    let background =
        |runtime: &Runtime, node: Element| runtime.store().get(node).expect("节点存在").style().visual.background;
    let base = background(&runtime, item);
    let center = runtime
        .store()
        .get(item)
        .expect("菜单项存在")
        .layout()
        .bounds()
        .center();

    // 悬停不写高亮；点击既不上报也不收起菜单。
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(background(&runtime, item), base, "禁用项不应有悬停底色");
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        runtime.component_mut::<PopupMenuItemHost>(id).unwrap().picked,
        None,
        "禁用项不产生选中动作"
    );
    assert_eq!(runtime.store().overlays().len(), 1, "禁用项点击后菜单保持打开");
}

#[test]
fn typing_in_the_same_frame_as_click_focus_reaches_the_field() {
    let mut runtime = Runtime::new(240, 160);
    let host = runtime.mount(Form::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let field = runtime.component_mut::<Form>(host).expect("宿主存在").field;
    let center = runtime
        .store()
        .get(field)
        .expect("输入框存在")
        .layout()
        .bounds()
        .center();
    // 点击与按键排在同一帧：焦点必须在派发时解析，不能用 push 时的旧值。
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.key("x", Some("x"), false, false);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some("x"),
        "同帧点击聚焦后的按键应进入输入框"
    );
}

#[test]
fn blur_repaints_the_old_caret_region() {
    let mut runtime = Runtime::new(240, 160);
    let host = runtime.mount(Form::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let field = runtime.component_mut::<Form>(host).expect("宿主存在").field;
    let center = runtime
        .store()
        .get(field)
        .expect("输入框存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert!(runtime.focused_ime_rect().is_some(), "输入框已聚焦");

    // 光标是渲染期叠加，失焦那一帧必须把旧焦点盒子登记损伤，
    // 否则亮相的那根线会留在帧缓冲上，看起来"一直显示"。
    runtime.blur();
    let report = runtime.run_frame(&mut no_host, 0.016);
    let region = report.region.expect("失焦必须重画旧光标区域");
    let bounds = runtime.store().get(field).expect("输入框存在").layout().bounds();
    assert!(
        weaveui::geom::intersects(region, bounds),
        "损伤区域 {region:?} 应覆盖旧光标所在的输入框 {bounds:?}"
    );
}

#[test]
fn blur_clears_the_focus_ring_via_lost_focus() {
    let mut runtime = Runtime::new(360, 320);
    // Form 不转发 on_event；焦点环由控件的 on_event 写，必须用会转发的宿主。
    let host = runtime.mount(MigratedControlsHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let field = runtime
        .component_mut::<MigratedControlsHost>(host)
        .expect("宿主存在")
        .field
        .as_ref()
        .expect("输入框存在")
        .root;
    let center = runtime
        .store()
        .get(field)
        .expect("输入框存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert!(
        runtime
            .store()
            .get(field)
            .expect("输入框存在")
            .style()
            .visual
            .focus_ring
            .is_some(),
        "聚焦时输入框写焦点环"
    );

    runtime.blur();
    runtime.run_frame(&mut no_host, 0.016);
    assert!(
        runtime
            .store()
            .get(field)
            .expect("输入框存在")
            .style()
            .visual
            .focus_ring
            .is_none(),
        "失焦必须经 LostFocus 让输入框清掉焦点环"
    );
}

#[derive(Default)]
struct MenuBarHost {
    bar: Option<MenuBar>,
    picked: Option<(usize, usize)>,
}

impl Component for MenuBarHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.width = Length::px(400.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.bar = Some(MenuBar::build(
            cx,
            root,
            28.0,
            &[("文件", &["新建", "退出"]), ("会话", &["清屏"])],
        ));
        root
    }

    fn on_child_action(
        &mut self,
        _from: weaveui::dom::WidgetId,
        action: &mut dyn std::any::Any,
        _cx: &mut Ctx<'_>,
    ) -> bool {
        let Some(MenuBarAction::Selected { menu, item }) = action.downcast_ref::<MenuBarAction>() else {
            return false;
        };
        self.picked = Some((*menu, *item));
        true
    }
}

#[test]
fn menu_bar_groups_titles_left_and_opens_one_menu_at_a_time() {
    let mut runtime = Runtime::new(400, 240);
    let id = runtime.mount(MenuBarHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let bounds_of = |runtime: &Runtime, node: Element| runtime.store().get(node).expect("节点存在").layout().bounds();
    let (bar_root, first, second) = {
        let bar = runtime
            .component_mut::<MenuBarHost>(id)
            .expect("宿主存在")
            .bar
            .as_ref()
            .expect("菜单栏存在");
        (
            bar.root,
            bar.title_root(0).expect("首标题"),
            bar.title_root(1).expect("次标题"),
        )
    };
    let bar_bounds = bounds_of(&runtime, bar_root);
    let first_bounds = bounds_of(&runtime, first);
    let second_bounds = bounds_of(&runtime, second);
    assert!(first_bounds.x0 < 20.0, "标题应靠左聚合");
    assert!(second_bounds.x0 > first_bounds.x1, "标题应相邻排列");
    assert!(
        second_bounds.x1 < bar_bounds.x1 - 100.0,
        "标题不应平分菜单栏宽度：{second_bounds:?} vs {bar_bounds:?}"
    );

    let center = first_bounds.center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1);

    let center = bounds_of(&runtime, second).center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1, "打开一个标题应关掉另一个");

    let item = runtime
        .component_mut::<MenuBarHost>(id)
        .expect("宿主存在")
        .bar
        .as_ref()
        .expect("菜单栏存在")
        .item_root(1, 0)
        .expect("菜单项存在");
    let center = bounds_of(&runtime, item).center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(
        runtime.component_mut::<MenuBarHost>(id).expect("宿主存在").picked,
        Some((1, 0))
    );
    assert!(runtime.store().overlays().is_empty());
}

#[test]
fn tab_is_business_input_for_a_passive_capture() {
    let mut runtime = Runtime::new(240, 160);
    let id = runtime.mount(Viewer::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);
    assert!(runtime.focus_passive(), "被动捕获面能取得焦点");

    runtime.key("Tab", None, false, false);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        runtime.component_mut::<Viewer>(id).expect("宿主存在").keys,
        vec!["Tab".to_owned()],
        "Tab 必须作为业务按键送到被动捕获面"
    );
    assert!(runtime.focus_passive(), "Tab 不该把焦点切走");
}

#[test]
fn hidden_subtree_does_not_take_passive_focus() {
    #[derive(Default)]
    struct HiddenViewer {
        capture: Element,
    }

    impl Component for HiddenViewer {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            let root = cx.create(NodeData::Div);
            let holder = cx.create_child(root, NodeData::Div);
            cx.set_layout(
                holder,
                LayoutStyle {
                    display: Display::None,
                    ..LayoutStyle::default()
                },
            );
            self.capture = cx.create_child(
                holder,
                NodeData::TextInput {
                    initial: "".into(),
                    placeholder: "".into(),
                    font: FontSpec::default(),
                    multiline: false,
                    secure: false,
                    placeholder_color: None,
                    selection_color: None,
                    passive: true,
                    ime: false,
                    context_menu: false,
                },
            );
            root
        }
    }

    let mut runtime = Runtime::new(240, 160);
    runtime.mount(HiddenViewer::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);
    assert!(!runtime.focus_passive(), "display:none 子树里的被动捕获面不可交互");
}

#[test]
fn hidden_subtree_input_is_skipped_by_tab_traversal() {
    #[derive(Default)]
    struct HiddenField {
        visible: Element,
    }

    impl Component for HiddenField {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            let root = cx.create(NodeData::Div);
            self.visible = cx.create_child(
                root,
                NodeData::TextInput {
                    initial: "".into(),
                    placeholder: "".into(),
                    font: FontSpec::default(),
                    multiline: false,
                    secure: false,
                    placeholder_color: None,
                    selection_color: None,
                    passive: false,
                    ime: false,
                    context_menu: false,
                },
            );
            let holder = cx.create_child(root, NodeData::Div);
            cx.set_layout(
                holder,
                LayoutStyle {
                    display: Display::None,
                    ..LayoutStyle::default()
                },
            );
            cx.create_child(
                holder,
                NodeData::TextInput {
                    initial: "".into(),
                    placeholder: "".into(),
                    font: FontSpec::default(),
                    multiline: false,
                    secure: false,
                    placeholder_color: None,
                    selection_color: None,
                    passive: false,
                    ime: false,
                    context_menu: false,
                },
            );
            root
        }
    }

    let mut runtime = Runtime::new(240, 160);
    let id = runtime.mount(HiddenField::default()).id;
    let field = runtime.component_mut::<HiddenField>(id).expect("宿主存在").visible;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    runtime.key("Tab", None, false, false);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(runtime.focused(), Some(field), "Tab 应聚焦可见输入框");

    runtime.key("Tab", None, false, false);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        runtime.focused(),
        Some(field),
        "display:none 子树里的输入框不进 Tab 序列"
    );
}

#[test]
fn clipboard_requests_from_a_component_reach_the_host() {
    let mut runtime = Runtime::new(240, 160);
    let id = runtime.mount(Viewer::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);
    assert!(runtime.focus_passive(), "被动捕获面能取得焦点");

    runtime.key("c", None, true, true);
    runtime.run_frame(&mut no_host, 0.016);
    assert!(
        runtime
            .component_mut::<Viewer>(id)
            .expect("宿主存在")
            .keys
            .contains(&"c".to_owned()),
        "Ctrl+Shift+C 先到捕获面"
    );
    assert_eq!(
        no_host.clipboard.as_deref(),
        Some("选中文本"),
        "组件请求的剪贴板文本要在帧末交给宿主"
    );
}

/// 消息接收探针：记录收到的 `u32` 消息，并把消息转成一条命令验证同帧路由。
#[derive(Default)]
struct MsgChild {
    root: Element,
    mailbox: Option<Mailbox>,
    hits: Vec<u32>,
    timer_commands: usize,
}

impl Component for MsgChild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        cx.set_layout(
            self.root,
            LayoutStyle {
                width: Length::px(40.0),
                height: Length::px(40.0),
                ..LayoutStyle::default()
            },
        );
        self.mailbox = Some(cx.mailbox());
        self.root
    }

    fn message(&mut self, msg: &mut dyn std::any::Any, cx: &mut Ctx<'_>) -> bool {
        let Some(value) = msg.downcast_ref::<u32>() else {
            return false;
        };
        self.hits.push(*value);
        cx.post(RawCommand::Timer {
            target: cx.widget_id(),
            tag: 77,
        });
        true
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        if matches!(command, RawCommand::Timer { tag: 77, .. }) {
            self.timer_commands += 1;
            return true;
        }
        false
    }
}

/// 父探针：记录是否有任何消息冒泡到它。
#[derive(Default)]
struct MsgParent {
    root: Element,
    child: Option<WidgetHandle>,
    bubbled: usize,
}

impl Component for MsgParent {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        cx.set_layout(
            self.root,
            LayoutStyle {
                width: Length::px(100.0),
                height: Length::px(100.0),
                ..LayoutStyle::default()
            },
        );
        self.child = Some(cx.mount(self.root, MsgChild::default()));
        self.root
    }

    fn message(&mut self, _msg: &mut dyn std::any::Any, _cx: &mut Ctx<'_>) -> bool {
        self.bubbled += 1;
        false
    }
}

#[test]
fn mailbox_messages_reach_the_owner_from_any_thread_without_bubbling() {
    let mut runtime = Runtime::new(240, 120);
    let host = runtime.mount(MsgParent::default());
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let child_id = runtime
        .component_mut::<MsgParent>(host.id)
        .expect("宿主存在")
        .child
        .expect("子实例存在")
        .id;
    let mailbox = runtime
        .component_mut::<MsgChild>(child_id)
        .expect("子实例存在")
        .mailbox
        .clone()
        .expect("build 期取过邮箱");

    // 从另一个线程投递：证明句柄可跨线程，数据在下一帧到达。
    let sender = mailbox.clone();
    std::thread::spawn(move || sender.send(7_u32))
        .join()
        .expect("发送线程不 panic");
    let report = runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(report.messages, 1, "本帧派发一条消息");

    let child = runtime.component_mut::<MsgChild>(child_id).expect("子实例存在");
    assert_eq!(child.hits, vec![7], "消息直落归属实例");
    assert_eq!(child.timer_commands, 1, "message 里产出的命令在同一帧路由");
    assert_eq!(
        runtime.component_mut::<MsgParent>(host.id).expect("宿主存在").bubbled,
        0,
        "消息不沿逻辑父链冒泡"
    );

    // 未认领的类型：静默丢弃，不投给任何实例。
    mailbox.send("不是 u32".to_string());
    let report = runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(report.messages, 0, "未认领的消息不计入派发数");
    assert_eq!(
        runtime.component_mut::<MsgChild>(child_id).expect("子实例存在").hits,
        vec![7]
    );

    // 卸载后再投递：按句柄失效契约静默丢弃，不 panic。
    assert!(runtime.unmount(child_id));
    mailbox.send(9_u32);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        runtime.component_mut::<MsgParent>(host.id).expect("宿主存在").bubbled,
        0,
        "卸载实例的消息不转投父级"
    );
}

/// 布局后回调探针：每帧请求回调，回调里记录 bounds 并改写文本。
#[derive(Default)]
struct AfterLayoutProbe {
    root: Element,
    label: Element,
    writes: usize,
    seen_width: Vec<f64>,
}

impl Component for AfterLayoutProbe {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        cx.set_layout(
            self.root,
            LayoutStyle {
                width: Length::px(120.0),
                height: Length::px(40.0),
                ..LayoutStyle::default()
            },
        );
        self.label = Text::build(cx, self.root, "0", FontSpec::default()).root;
        self.root
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        cx.request_after_layout();
    }

    fn after_layout(&mut self, cx: &mut Ctx<'_>) {
        self.writes += 1;
        if let Some(bounds) = cx.bounds(self.root) {
            self.seen_width.push(bounds.width());
        }
        // 回调里写纯视觉：损伤并入本帧渲染。`set_text` 这类需要重排的写入按契约
        // 留到下一帧（文本单向回流：测量排版 → shape → 绘制复用，绘制期不重排）。
        let tone = if self.writes.is_multiple_of(2) {
            weaveui::geom::Color::BLACK
        } else {
            weaveui::geom::Color::WHITE
        };
        cx.edit_visual(self.label, |visual| {
            visual.background = tone;
        });
    }
}

#[test]
fn after_layout_callback_sees_final_bounds_and_damages_same_frame() {
    let mut runtime = Runtime::new(240, 120);
    let id = runtime.mount(AfterLayoutProbe::default()).id;
    let mut no_host = NoHost::default();

    let report = runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(report.after_layouts, 1, "每帧请求一次就回调一次");
    let probe = runtime.component_mut::<AfterLayoutProbe>(id).expect("宿主存在");
    assert_eq!(probe.seen_width, vec![120.0], "回调拿到的是布局后的最终 bounds");

    // 静止帧之外，回调内的写入要在同一帧产生损伤并渲染。
    let report = runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(report.after_layouts, 1);
    assert!(report.region.is_some(), "回调里的 set_text 损伤并入本帧渲染");
    assert_eq!(
        runtime.component_mut::<AfterLayoutProbe>(id).expect("宿主存在").writes,
        2
    );
}

#[test]
fn explicit_focus_reaches_the_widget_not_only_the_primitive() {
    let mut runtime = Runtime::new(360, 320);
    let host = runtime.mount(MigratedControlsHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let field = runtime
        .component_mut::<MigratedControlsHost>(host)
        .expect("宿主存在")
        .field
        .as_ref()
        .expect("输入框存在")
        .root;
    runtime.focus(field);
    runtime.run_frame(&mut no_host, 0.016);
    assert!(
        runtime
            .store()
            .get(field)
            .expect("输入框存在")
            .style()
            .visual
            .focus_ring
            .is_some(),
        "显式聚焦必须让 Input 控件收到 GotFocus"
    );

    runtime.blur();
    runtime.run_frame(&mut no_host, 0.016);
    assert!(
        runtime
            .store()
            .get(field)
            .expect("输入框存在")
            .style()
            .visual
            .focus_ring
            .is_none(),
        "显式失焦必须让 Input 控件收到 LostFocus"
    );
}
