//! 核心闭环：build 一次、事件直写 DOM、局部重绘、命中与基础控件。

#![allow(unused_imports)]

mod common;

use common::*;
use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::*;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::*;
#[test]
fn widget_builds_once_and_repaints_only_its_own_region() {
    let mut runtime = Runtime::new(200, 120);
    let id = runtime.mount(Counter::default()).id;
    let mut host = NoHost::default();

    let first = runtime.run_frame(&mut host, 0.016);
    assert!(first.region.is_some(), "首帧必须完成一次布局与绘制");

    let (button, title) = {
        let counter = runtime.component_mut::<Counter>(id).expect("实例存在");
        (counter.button, counter.title)
    };
    assert_eq!(find_text(runtime.store(), title).as_deref(), Some("0"));

    let bounds = runtime.store().get(button).expect("按钮存在").layout().bounds();
    let center = bounds.center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    let clicked = runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.component_mut::<Counter>(id).expect("实例存在").count, 1);
    assert_eq!(
        find_text(runtime.store(), title).as_deref(),
        Some("1"),
        "文本由 Component 直接改写"
    );

    let region = clicked.region.expect("点击必须重画");
    assert!(
        region.width() < 200.0 && region.height() < 120.0,
        "只重画受影响区域，实得 {region:?}"
    );

    let idle = runtime.run_frame(&mut host, 0.016);
    assert!(idle.region.is_none(), "没有写入的帧不重画");
}

#[derive(Default)]
struct Toolbar {
    left: Element,
    right: Element,
    last: &'static str,
}

impl Component for Toolbar {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Row;
        layout.padding = weaveui::geom::Edges::all(4.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.left = Button::build(cx, root, "左").root;
        self.right = Button::build(cx, root, "右").root;
        root
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if *key == self.left {
            self.last = "左";
            true
        } else if *key == self.right {
            self.last = "右";
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct Panel {
    progress: Option<Progress>,
    progress_value: f64,
    check: Option<Checkbox>,
    checked: bool,
    tag: Option<Tag>,
}

impl Component for Panel {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.width = weaveui::dom::Length::px(220.0);
        layout.gap = weaveui::geom::Size::new(8.0, 8.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        self.tag = Some(Tag::build(cx, root, "TDesign", ControlTone::Primary));
        Divider::build(cx, root);
        self.progress_value = 0.25;
        self.progress = Some(Progress::build(cx, root, self.progress_value));
        self.check = Some(Checkbox::build(cx, root, "启用", self.checked));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        let Some(check) = &self.check else {
            return false;
        };
        if *key != check.root {
            return false;
        }
        self.checked = !self.checked;
        check.set_checked(cx, self.checked);
        if let Some(progress) = &self.progress {
            self.progress_value = if self.checked { 0.75 } else { 0.25 };
            progress.set_value(cx, self.progress_value);
        }
        true
    }
}

fn count_icons(store: &Dom, root: Element) -> usize {
    let Some(node) = store.get(root) else {
        return 0;
    };
    let own = usize::from(matches!(node.data(), NodeData::Icon { .. }));
    own + store
        .children(root)
        .iter()
        .map(|child| count_icons(store, *child))
        .sum::<usize>()
}

#[derive(Default)]
struct Settings {
    switch: Option<Switch>,
    switched: bool,
    radios: Option<RadioGroup>,
    selected_radio: usize,
}

impl Component for Settings {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.width = weaveui::dom::Length::px(220.0);
        layout.gap = weaveui::geom::Size::new(8.0, 8.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.switch = Some(Switch::build(cx, root, self.switched));
        self.radios = Some(RadioGroup::build(cx, root, &["甲", "乙", "丙"], 0));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if let Some(switch) = &self.switch
            && *key == switch.root
        {
            self.switched = !self.switched;
            switch.set_on(cx, self.switched);
            return true;
        }
        if let Some(radios) = &self.radios
            && let Some(index) = radios.index_of(*key)
        {
            self.selected_radio = index;
            radios.select(cx, index);
            return true;
        }
        false
    }
}

#[derive(Default)]
struct Nav {
    tabs: Option<Tabs>,
    selected_tab: usize,
    list: Option<List>,
    selected_list: Option<usize>,
}

impl Component for Nav {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.width = weaveui::dom::Length::px(260.0);
        layout.gap = weaveui::geom::Size::new(8.0, 8.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.tabs = Some(Tabs::build(cx, root, &["首页", "设置", "关于"], 0, TabsTheme::Normal));
        self.list = Some(List::build(cx, root, &["A", "B", "C"], None));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if let Some(tabs) = &self.tabs
            && let Some(index) = tabs.index_of(*key)
        {
            self.selected_tab = index;
            tabs.select(cx, index);
            return true;
        }
        if let Some(list) = &self.list
            && let Some(index) = list.index_of(*key)
        {
            self.selected_list = Some(index);
            list.select(cx, Some(index));
            return true;
        }
        false
    }
}

#[derive(Default)]
struct Explorer {
    tree: Option<Tree>,
    expanded: std::collections::HashSet<u64>,
    selected: Option<u64>,
    /// 最近一次 `Selected` 携带的连击次数。
    selected_clicks: u8,
    /// 行主体单击是否等价于展开开关。
    toggle_on_row_click: bool,
    /// 待写入树的整份数据：测试用 `tick` 模拟宿主推送。
    pending: Option<Vec<TreeNode>>,
}

impl Component for Explorer {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(10.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        let tree = Tree::build(
            cx,
            root,
            vec![
                TreeNode::branch(1, "A", vec![TreeNode::leaf(2, "A1"), TreeNode::leaf(3, "A2")]),
                TreeNode::leaf(4, "B"),
            ],
        );
        tree.set_toggle_on_row_click(self.toggle_on_row_click);
        self.tree = Some(tree);
        root
    }

    fn on_child_action(
        &mut self,
        _from: weaveui::dom::WidgetId,
        action: &mut dyn std::any::Any,
        _cx: &mut Ctx<'_>,
    ) -> bool {
        match action.downcast_ref::<weaveui::widget::TreeAction>() {
            Some(weaveui::widget::TreeAction::Toggled(id)) => {
                if !self.expanded.remove(id) {
                    self.expanded.insert(*id);
                }
                true
            }
            Some(weaveui::widget::TreeAction::Selected { id, clicks }) => {
                self.selected = Some(*id);
                self.selected_clicks = *clicks;
                true
            }
            Some(weaveui::widget::TreeAction::Dropped { .. }) => true,
            None => false,
        }
    }

    fn tick(&mut self, _dt: f64, _cx: &mut Ctx<'_>) {
        let Some(nodes) = self.pending.take() else {
            return;
        };
        if let Some(tree) = &self.tree {
            tree.set_nodes(nodes);
        }
    }
}

#[derive(Default)]
struct Scroller {
    scroll: Option<Scroll>,
    content: Element,
}

impl Component for Scroller {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(10.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let scroll = Scroll::build(cx, root, 200.0, 100.0);
        let content = cx.create_child(scroll.root, NodeData::Div);
        let mut content_layout = LayoutStyle::default();
        let mut content_visual = VisualStyle::default();
        content_layout.width = Length::px(200.0);
        content_layout.height = Length::px(400.0);
        content_visual.background = weaveui::geom::Color::WHITE;
        cx.set_layout(content, content_layout);
        cx.set_visual(content, content_visual);

        self.scroll = Some(scroll);
        self.content = content;
        root
    }
}

#[test]
fn scroll_moves_its_content_on_wheel() {
    let mut runtime = Runtime::new(260, 200);
    let id = runtime.mount(Scroller::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (scroll, content) = {
        let scroller = runtime.component_mut::<Scroller>(id).unwrap();
        (scroller.scroll.unwrap().root, scroller.content)
    };
    let before = runtime.store().get(content).unwrap().layout().bounds().min_y();
    let center = runtime.store().get(scroll).unwrap().layout().bounds().center();

    // 指针先落在滚动容器里，滚轮才归它。
    runtime.pointer_move(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    runtime.wheel(0.0, 40.0);
    let frame = runtime.run_frame(&mut host, 0.016);

    let offset = match &runtime.store().get(scroll).unwrap().state().primitive {
        PrimitiveState::ScrollView(state) => state.offset,
        _ => panic!("必须是滚动状态"),
    };
    assert!(offset > 0.0, "滚轮必须移动内容，实得 {offset}");
    let after = runtime.store().get(content).unwrap().layout().bounds().min_y();
    assert!(after < before, "内容必须跟着偏移上移：{before} → {after}");
    assert!(frame.region.is_some(), "滚动要重画");
}

#[derive(Default)]
struct DragBoard {
    source: Element,
    zone: Element,
    drops: usize,
    started: bool,
}

impl Component for DragBoard {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.gap = weaveui::geom::Size::new(10.0, 10.0);
        layout.width = Length::px(220.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        self.source = card(cx, root, "拖我", Length::px(60.0), Length::px(32.0));
        self.zone = card(cx, root, "放这里", Length::px(200.0), Length::px(60.0));
        root
    }

    fn drag_payload(&self, node: Element) -> Option<weaveui::dom::DragPayload> {
        (node == self.source).then(|| weaveui::dom::DragPayload::text("item"))
    }

    fn accepts_drop(&self, node: Element, payload: &weaveui::dom::DragPayload) -> bool {
        node == self.zone && *payload == weaveui::dom::DragPayload::text("item")
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        if matches!(command, RawCommand::DragStart { .. }) {
            self.started = true;
            return true;
        }
        let RawCommand::Drop { key, payload, .. } = command else {
            return false;
        };
        if *key != self.zone || *payload != weaveui::dom::DragPayload::text("item") {
            return false;
        }
        self.drops += 1;
        true
    }
}

fn card(cx: &mut Ctx<'_>, parent: Element, text: &str, width: Length, height: Length) -> Element {
    let node = cx.create_child(parent, NodeData::Div);
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.justify_content = weaveui::dom::JustifyContent::Center;
    layout.align_items = weaveui::dom::AlignItems::Center;
    layout.width = width;
    layout.height = height;
    visual.background = cx.theme().bg(weaveui::widget::BgToken::Component);
    visual.corner_radius = weaveui::geom::Corners::all(4.0);
    cx.set_layout(node, layout);
    cx.set_visual(node, visual);
    let label = cx.create_child(
        node,
        NodeData::Text {
            content: text.into(),
            font: FontSpec::default(),
        },
    );
    cx.set_layout(label, LayoutStyle::default());
    cx.set_visual(label, VisualStyle::default());
    node
}

#[test]
fn drag_drops_on_the_hit_node() {
    let mut runtime = Runtime::new(300, 220);
    let id = runtime.mount(DragBoard::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (source, zone) = {
        let board = runtime.component_mut::<DragBoard>(id).unwrap();
        (board.source, board.zone)
    };
    let from = runtime.store().get(source).unwrap().layout().bounds().center();
    let to = runtime.store().get(zone).unwrap().layout().bounds().center();

    // 与真实宿主一致：每个事件之后跑一帧（命中按当帧指针位置计算）。
    runtime.pointer_down(from.x, from.y);
    runtime.run_frame(&mut host, 0.016);
    runtime.pointer_move(from.x + 20.0, from.y + 4.0);
    runtime.run_frame(&mut host, 0.016);
    runtime.pointer_move(to.x, to.y);
    runtime.pointer_up(to.x, to.y);
    runtime.run_frame(&mut host, 0.016);

    let board = runtime.component_mut::<DragBoard>(id).unwrap();
    assert!(board.started, "拖动必须真正开始");
    assert_eq!(board.drops, 1, "投放必须落到命中节点");
}

#[derive(Default)]
struct Themed {
    panel: Element,
}

impl Component for Themed {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.panel = root;
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.width = Length::px(120.0);
        layout.height = Length::px(40.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.sync(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let background = cx.theme().bg(weaveui::widget::BgToken::Page);
        cx.edit_visual(self.panel, |visual| visual.background = background);
    }
}

#[test]
fn theme_switch_rewrites_widget_styles() {
    let mut runtime = Runtime::new(200, 100);
    let id = runtime.mount(Themed::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let panel = runtime.component_mut::<Themed>(id).unwrap().panel;
    let light = runtime.store().get(panel).unwrap().style().visual.background;

    runtime.ui_mut().set_theme(weaveui::widget::UiTheme::dark());
    runtime.run_frame(&mut host, 0.016);
    let dark = runtime.store().get(panel).unwrap().style().visual.background;

    assert_ne!(light, dark, "换主题后保留式 Component 必须重写自己的样式");
}

#[derive(Default)]
struct Quantity {
    number: Option<InputNumber>,
}

impl Component for Quantity {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(10.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.number = Some(InputNumber::build(cx, root, 5.0, 0.0, 10.0, 1.0));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let Some(number) = &mut self.number else {
            return false;
        };
        match command {
            RawCommand::Click { key: Some(key), .. } if number.is_inc(*key) => {
                number.step(cx, 1.0);
                true
            }
            RawCommand::Click { key: Some(key), .. } if number.is_dec(*key) => {
                number.step(cx, -1.0);
                true
            }
            RawCommand::TextChanged { value, .. } if number.is_input(command) => {
                number.commit(cx, value);
                true
            }
            _ => false,
        }
    }
}

fn click_node(runtime: &mut Runtime, host: &mut NoHost, node: Element) {
    let center = runtime.store().get(node).expect("节点存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(host, 0.016);
}

#[test]
fn input_number_steps_and_clamps() {
    let mut runtime = Runtime::new(320, 160);
    let id = runtime.mount(Quantity::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (inc, dec, input) = {
        let number = runtime.component_mut::<Quantity>(id).unwrap().number.as_ref().unwrap();
        (number.inc_root(), number.dec_root(), number.input_root())
    };
    assert_eq!(input_value(runtime.store(), input).as_deref(), Some("5"));

    click_node(&mut runtime, &mut host, inc);
    assert_eq!(number_value(&runtime, input), 6.0);
    assert_eq!(
        input_value(runtime.store(), input).as_deref(),
        Some("6"),
        "文本跟着值走"
    );

    click_node(&mut runtime, &mut host, dec);
    click_node(&mut runtime, &mut host, dec);
    assert_eq!(number_value(&runtime, input), 4.0);

    // 连点到底：夹在上限。
    for _ in 0..10 {
        click_node(&mut runtime, &mut host, inc);
    }
    assert_eq!(number_value(&runtime, input), 10.0);
    assert_eq!(input_value(runtime.store(), input).as_deref(), Some("10"));
}

#[derive(Default)]
struct Spinner {
    loading: Option<Loading>,
}

impl Component for Spinner {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(10.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.loading = Some(Loading::build(cx, root, "加载中"));
        root
    }

    fn command(&mut self, _command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        false
    }
}

#[test]
fn loading_spins_and_schedules_its_own_frames() {
    let mut runtime = Runtime::new(240, 120);
    let id = runtime.mount(Spinner::default()).id;
    let mut host = NoHost::default();
    let first = runtime.run_frame(&mut host, 0.016);

    let icon = runtime
        .component_mut::<Spinner>(id)
        .unwrap()
        .loading
        .as_ref()
        .unwrap()
        .icon_root();
    let transform = |runtime: &Runtime| runtime.store().get(icon).expect("图标存在").style().visual.transform;
    let first_transform = transform(&runtime);
    assert_ne!(first_transform, weaveui::geom::Affine::IDENTITY, "首帧就该转起来");
    assert!(first.region.is_some(), "转圈要重画");
    assert!(runtime.frame_delay().is_some(), "动画必须自己预约下一帧");

    runtime.run_frame(&mut host, 0.05);
    assert_ne!(transform(&runtime), first_transform, "相位继续推进");
}

#[derive(Default)]
struct Toaster {
    button: Element,
    message: Option<Message>,
}

impl Component for Toaster {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.width = Length::px(220.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.button = Button::build(cx, root, "保存").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(key), .. } = command
            && *key == self.button
        {
            if let Some(old) = self.message.take() {
                cx.unmount(old.handle(cx));
            }
            self.message = Some(Message::show(cx, "已保存", 1.0));
            return true;
        }
        false
    }

    fn on_child_action(
        &mut self,
        _from: weaveui::dom::WidgetId,
        action: &mut dyn std::any::Any,
        cx: &mut Ctx<'_>,
    ) -> bool {
        if action.downcast_ref::<MessageAction>().is_none() {
            return false;
        }
        if let Some(message) = self.message.take() {
            cx.unmount(message.handle(cx));
        }
        true
    }
}

#[derive(Default)]
struct MultiToaster {
    button: Element,
    messages: Vec<Message>,
}

impl Component for MultiToaster {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let layout = LayoutStyle {
            padding: weaveui::geom::Edges::all(10.0),
            width: Length::px(160.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(root, layout);
        cx.set_visual(root, VisualStyle::default());
        self.button = Button::build(cx, root, "再来一条").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(key), .. } = command
            && *key == self.button
        {
            self.messages.push(Message::show(cx, "操作提示", 5.0));
            return true;
        }
        false
    }

    fn on_child_action(
        &mut self,
        _from: weaveui::dom::WidgetId,
        action: &mut dyn std::any::Any,
        cx: &mut Ctx<'_>,
    ) -> bool {
        if action.downcast_ref::<MessageAction>().is_none() {
            return false;
        }
        while let Some(message) = self.messages.pop() {
            cx.unmount(message.handle(cx));
        }
        true
    }
}

#[test]
fn multiple_messages_stack_vertically() {
    let mut runtime = Runtime::new(400, 240);
    let id = runtime.mount(MultiToaster::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let button = runtime.component_mut::<MultiToaster>(id).unwrap().button;
    let center = runtime.store().get(button).unwrap().layout().bounds().center();
    for _ in 0..2 {
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(&mut host, 0.016);
    }

    let overlays = runtime.store().overlays().to_vec();
    assert_eq!(overlays.len(), 2, "两条消息各自成层");
    let first = *runtime.store().get(overlays[0].root).unwrap().layout();
    let second = *runtime.store().get(overlays[1].root).unwrap().layout();
    assert!(second.origin.y > first.origin.y, "后发的消息排在第一条下方");
    let delta = second.origin.y - first.origin.y;
    assert!(
        (delta - (first.size.height + 8.0)).abs() < 0.5,
        "间距取前一条的实际高度 + 8px，实测 {delta}"
    );
    assert_eq!(first.origin.x, second.origin.x, "仍保持水平居中");
}

#[derive(Default)]
struct HostToast {
    button: Element,
    messages: Option<MessageHost>,
}

impl Component for HostToast {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.button = Button::build(cx, root, "提示").root;
        self.messages = Some(MessageHost::build(cx, root));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(key), .. } = command
            && *key == self.button
        {
            self.messages.as_ref().expect("宿主已建").show(cx, "操作提示", 1.0);
            return true;
        }
        false
    }
}

#[test]
fn message_host_stacks_and_reclaims_its_messages() {
    let mut runtime = Runtime::new(400, 240);
    let id = runtime.mount(HostToast::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let button = runtime.component_mut::<HostToast>(id).expect("宿主存在").button;
    let center = runtime
        .store()
        .get(button)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    for _ in 0..2 {
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(&mut host, 0.016);
    }

    let overlays = runtime.store().overlays().to_vec();
    assert_eq!(overlays.len(), 2, "MessageHost 应保留两条消息");
    let first = *runtime.store().get(overlays[0].root).unwrap().layout();
    let second = *runtime.store().get(overlays[1].root).unwrap().layout();
    assert!(second.origin.y > first.origin.y, "后发的消息排在第一条下方");

    // 到点后各自关闭，宿主按 from 精确回收，不残留浮层与隐藏实例。
    runtime.run_frame(&mut host, 1.2);
    runtime.run_frame(&mut host, 0.05);
    assert!(runtime.store().overlays().is_empty(), "自动关闭后不应残留浮层");
}

#[test]
fn message_auto_closes_on_its_timer() {
    let mut runtime = Runtime::new(300, 200);
    let id = runtime.mount(Toaster::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let button = runtime.component_mut::<Toaster>(id).unwrap().button;
    let center = runtime
        .store()
        .get(button)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1, "消息已弹出");
    assert!(runtime.frame_delay().is_some(), "有定时器就要排帧");

    // 越过 1s：到期命令回投宿主，宿主关闭浮层。
    runtime.run_frame(&mut host, 1.1);
    assert!(runtime.store().overlays().is_empty(), "到期后自动收起");
    assert!(runtime.component_mut::<Toaster>(id).unwrap().message.is_none());
}

#[test]
fn message_uses_filled_icon_and_keeps_a_gap_to_the_text() {
    let mut runtime = Runtime::new(360, 200);
    let id = runtime.mount(Toaster::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let button = runtime.component_mut::<Toaster>(id).unwrap().button;
    let center = runtime
        .store()
        .get(button)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    let overlay = runtime.store().overlays()[0].root;
    let children = runtime.store().children(overlay);
    assert_eq!(children.len(), 2, "消息只有图标 + 文本两个子节点");
    let icon = runtime.store().get(children[0]).expect("图标存在");
    let NodeData::Icon { icon: glyph, size } = icon.data() else {
        panic!("首个子节点必须是图标");
    };
    assert_eq!(
        *glyph,
        Icon::named("info-circle-filled"),
        "info 用填充版，小尺寸下点更清晰"
    );
    assert_eq!(*size, 20.0);
    let icon_bounds = icon.layout().bounds();
    let text_bounds = runtime.store().get(children[1]).expect("文本存在").layout().bounds();
    assert!(
        (text_bounds.x0 - icon_bounds.x1 - 8.0).abs() < 0.5,
        "图标与文本间距应为 8px：icon={icon_bounds:?} text={text_bounds:?}"
    );
}

#[derive(Default)]
struct Gauge {
    slider: Option<Slider>,
    last: Option<f64>,
}

impl Component for Gauge {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(10.0);
        layout.width = Length::px(240.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.slider = Some(Slider::build(cx, root, 0.0, 100.0, 0.0));
        root
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        let RawCommand::SliderChanged { key, value, .. } = command else {
            return false;
        };
        let Some(slider) = &self.slider else {
            return false;
        };
        if *key != slider.root {
            return false;
        }
        self.last = Some(*value);
        true
    }
}

#[test]
fn slider_drags_the_primitive_and_reports_the_value() {
    let mut runtime = Runtime::new(300, 120);
    let id = runtime.mount(Gauge::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let slider = runtime.component_mut::<Gauge>(id).unwrap().slider.expect("滑块已建");
    let bounds = runtime.store().get(slider.root).expect("滑块存在").layout().bounds();

    // 按在轨道中点：把手中心跟手，值应落在 50 附近。
    let center = bounds.center();
    runtime.pointer_down(center.x, center.y);
    let frame = runtime.run_frame(&mut host, 0.016);

    let reported = runtime
        .component_mut::<Gauge>(id)
        .unwrap()
        .last
        .expect("收到 SliderChanged");
    assert!((reported - 50.0).abs() < 1.0, "中点应接近 50，实得 {reported}");
    let stored = match &runtime.store().get(slider.root).unwrap().state().primitive {
        PrimitiveState::Slider(state) => state.value,
        _ => panic!("必须是滑块状态"),
    };
    assert!((stored - reported).abs() < f64::EPSILON, "状态与上报必须一致");
    let region = frame.region.expect("拖动要重画");
    assert!(region.width() < 300.0, "只重画滑块所在区域，实得 {region:?}");
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
}

#[derive(Default)]
struct Picker {
    select: Option<Select>,
    selected: Option<usize>,
}

impl Component for Picker {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(10.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.selected = Some(0);
        self.select = Some(Select::build(cx, root, &["甲", "乙", "丙"], self.selected));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let Some(select) = &self.select else {
            return false;
        };
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        let Some(index) = select.option_at(*key) else {
            return false;
        };
        self.selected = Some(index);
        select.select(cx, index);
        true
    }
}

#[test]
fn select_drops_down_and_commits_a_value() {
    let mut runtime = Runtime::new(300, 240);
    let id = runtime.mount(Picker::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    assert!(runtime.store().overlays().is_empty());
    let trigger = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
        .as_ref()
        .expect("选择器存在")
        .root;
    assert_eq!(
        find_text(runtime.store(), runtime.store().children(trigger)[0]),
        Some("甲".into())
    );

    // 点触发器：锚定浮层展开，三项都是真实行节点。
    let trigger = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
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
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.store().overlays().len(), 1);
    let trigger = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
        .as_ref()
        .unwrap()
        .root;
    let children = runtime.store().children(trigger).to_vec();
    let trigger_bounds = runtime.store().get(trigger).unwrap().layout().bounds();
    let label_bounds = runtime.store().get(children[0]).unwrap().layout().bounds();
    let arrow_style = runtime.store().get(children[1]).unwrap().style().visual;
    assert!(
        (label_bounds.center().y - trigger_bounds.center().y).abs() < 1.0,
        "选中文字必须相对触发器垂直居中"
    );
    assert_eq!(arrow_style.pointer_events, weaveui::dom::PointerEvents::None);
    let menu_root = runtime.store().overlays()[0].root;
    let overlay_width = runtime.store().get(menu_root).unwrap().layout().bounds().width();
    assert!(
        (overlay_width - trigger_bounds.width()).abs() < 0.5,
        "下拉面板宽度必须等于触发器宽度"
    );
    let option = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
        .as_ref()
        .unwrap()
        .option_root(1)
        .expect("第二项存在");
    let option_bounds = runtime.store().get(option).unwrap().layout().bounds();
    let option_text = runtime.store().children(option)[0];
    let option_text_bounds = runtime.store().get(option_text).unwrap().layout().bounds();
    assert!(
        (option_text_bounds.center().y - option_bounds.center().y).abs() < 1.0,
        "下拉选项文字必须相对行盒垂直居中"
    );

    // 点第二项：写入值、收起、删除菜单子树。
    let center = runtime
        .store()
        .get(option)
        .expect("选项存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.component_mut::<Picker>(id).unwrap().selected, Some(1));
    let trigger = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
        .as_ref()
        .expect("选择器存在")
        .root;
    assert_eq!(
        find_text(runtime.store(), runtime.store().children(trigger)[0]),
        Some("乙".into())
    );
    assert!(runtime.store().overlays().is_empty());
    assert!(runtime.store().get(menu_root).is_none());

    // 再打开后点外部：只收起，不改值。
    let trigger = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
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
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1);

    runtime.pointer_down(5.0, 5.0);
    runtime.pointer_up(5.0, 5.0);
    runtime.run_frame(&mut host, 0.016);

    assert!(runtime.store().overlays().is_empty());
    let trigger = runtime
        .component_mut::<Picker>(id)
        .unwrap()
        .select
        .as_ref()
        .expect("选择器存在")
        .root;
    assert_eq!(
        find_text(runtime.store(), runtime.store().children(trigger)[0]),
        Some("乙".into())
    );
}

#[derive(Default)]
struct MenuItemHost {
    button: Element,
    menu: Option<weaveui::widget::OverlayHandle>,
}

impl Component for MenuItemHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.padding = weaveui::geom::Edges::all(8.0);
        layout.width = Length::px(220.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.button = Button::build(cx, root, "打开菜单").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } if *key == self.button => {
                if self.menu.is_none() {
                    let handle = cx.open_overlay(OverlaySpec::at(40.0, 60.0).fit_content().dismiss(DismissPolicy::All));
                    let mut layout = LayoutStyle::default();
                    let mut visual = VisualStyle::default();
                    layout.width = Length::px(120.0);
                    layout.height = Length::px(80.0);
                    visual.background = weaveui::geom::Color::WHITE;
                    cx.set_layout(handle.root, layout);
                    cx.set_visual(handle.root, visual);
                    let label = cx.create_child(
                        handle.root,
                        NodeData::Text {
                            content: "菜单".into(),
                            font: FontSpec::default(),
                        },
                    );
                    cx.set_layout(label, LayoutStyle::default());
                    cx.set_visual(label, VisualStyle::default());
                    self.menu = Some(handle);
                }
                true
            }
            RawCommand::OverlayDismiss { key, .. } if self.menu.is_some_and(|menu| menu.key == *key) => {
                if let Some(handle) = self.menu.take() {
                    cx.close_overlay(handle);
                }
                true
            }
            _ => false,
        }
    }
}

#[test]
fn overlay_opens_and_dismisses_by_handle() {
    let mut runtime = Runtime::new(300, 200);
    let id = runtime.mount(MenuItemHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let button = runtime.component_mut::<MenuItemHost>(id).unwrap().button;
    let center = runtime
        .store()
        .get(button)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.store().overlays().len(), 1, "浮层已入栈");
    let menu_root = runtime.store().overlays()[0].root;
    assert!(runtime.store().get(menu_root).is_some());

    // 点浮层外部：运行时把关闭请求回投 owner，Component 用句柄关掉。
    runtime.pointer_down(5.0, 5.0);
    runtime.pointer_up(5.0, 5.0);
    runtime.run_frame(&mut host, 0.016);

    assert!(runtime.store().overlays().is_empty(), "浮层已关");
    assert!(runtime.store().get(menu_root).is_none(), "内容子树一起删除");
    assert!(runtime.component_mut::<MenuItemHost>(id).unwrap().menu.is_none());
}

#[test]
fn tree_expands_collapses_and_selects() {
    let mut runtime = Runtime::new(300, 300);
    let id = runtime.mount(Explorer::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let root = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .root;
    let visible = |runtime: &Runtime| {
        runtime
            .store()
            .children(root)
            .iter()
            .filter(|node| runtime.store().get(**node).unwrap().style().layout.display != Display::None)
            .count()
    };
    assert_eq!(visible(&runtime), 2);

    let arrow = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .arrow_of(1)
        .expect("分支有箭头");
    let center = runtime.store().get(arrow).expect("箭头存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    let child = {
        let tree = runtime.component_mut::<Explorer>(id).unwrap().tree.as_ref().unwrap();
        tree.row_of(2).expect("第一子行存在")
    };
    assert_eq!(visible(&runtime), 4, "展开后多出两个子行");
    assert!(runtime.component_mut::<Explorer>(id).unwrap().expanded.contains(&1));

    // 点子行：只选中，不改变展开态。
    let center = runtime.store().get(child).expect("子行存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.component_mut::<Explorer>(id).unwrap().selected, Some(2));
    assert_eq!(visible(&runtime), 4);

    // 再点箭头：收起后回到两行。
    let arrow = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .arrow_of(1)
        .expect("分支有箭头");
    let center = runtime.store().get(arrow).expect("箭头存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(visible(&runtime), 2);
}

/// 打开「行主体即展开开关」后：分支行整行开合，且只上报 `Toggled`。
#[test]
fn tree_row_click_toggles_expand_when_policy_enabled() {
    let mut runtime = Runtime::new(300, 300);
    let explorer = Explorer {
        toggle_on_row_click: true,
        ..Explorer::default()
    };
    let id = runtime.mount(explorer).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let tree = runtime.component_mut::<Explorer>(id).unwrap().tree.clone().unwrap();
    assert!(!tree.is_expanded(1), "初始收起");

    let click = |runtime: &mut Runtime, host: &mut NoHost, node: Element| {
        let center = runtime.store().get(node).expect("节点存在").layout().bounds().center();
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(host, 0.016);
    };

    let row = tree.row_of(1).expect("分支行");
    click(&mut runtime, &mut host, row);
    assert!(tree.is_expanded(1), "行主体单击应展开分支");
    assert!(
        runtime.component_mut::<Explorer>(id).unwrap().expanded.contains(&1),
        "宿主收到 Toggled"
    );
    assert_eq!(
        runtime.component_mut::<Explorer>(id).unwrap().selected,
        Some(1),
        "行主体仍然选中"
    );
    assert!(tree.row_of(2).is_some(), "展开后子行进池");

    // 叶子行行为不变：只选中、不展开。
    let leaf = tree.row_of(4).expect("叶子行");
    click(&mut runtime, &mut host, leaf);
    assert_eq!(runtime.component_mut::<Explorer>(id).unwrap().selected, Some(4));
    assert!(!tree.is_expanded(4));

    // 再点分支行：收起。
    let row = tree.row_of(1).expect("分支行");
    click(&mut runtime, &mut host, row);
    assert!(!tree.is_expanded(1), "再点一次收起");
}

/// 连击次数由 Runtime 判定，Tree 原样转进 `Selected`：同实体连点两次 → `clicks == 2`。
#[test]
fn tree_reports_click_count_on_selected() {
    let mut runtime = Runtime::new(300, 300);
    let id = runtime.mount(Explorer::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let tree = runtime.component_mut::<Explorer>(id).unwrap().tree.clone().unwrap();
    let row = tree.row_of(4).expect("叶子行");
    let center = runtime.store().get(row).expect("行存在").layout().bounds().center();
    let click = |runtime: &mut Runtime, host: &mut NoHost| {
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(host, 0.016);
    };

    click(&mut runtime, &mut host);
    assert_eq!(
        runtime.component_mut::<Explorer>(id).unwrap().selected_clicks,
        1,
        "第一次是单击"
    );
    click(&mut runtime, &mut host);
    assert_eq!(
        runtime.component_mut::<Explorer>(id).unwrap().selected_clicks,
        2,
        "窗口内第二次是双击"
    );
}

#[test]
fn tree_set_nodes_reconciles_rows_and_keeps_expansion() {
    let mut runtime = Runtime::new(300, 300);
    let id = runtime.mount(Explorer::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let root = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .root;
    let visible = |runtime: &Runtime| {
        runtime
            .store()
            .children(root)
            .iter()
            .filter(|node| {
                runtime
                    .store()
                    .get(**node)
                    .is_some_and(|node| node.style().layout.display != Display::None)
            })
            .count()
    };
    let click = |runtime: &mut Runtime, host: &mut NoHost, node: Element| {
        let center = runtime.store().get(node).expect("节点存在").layout().bounds().center();
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(host, 0.016);
    };

    let arrow = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .arrow_of(1)
        .expect("分支有箭头");
    click(&mut runtime, &mut host, arrow);
    assert_eq!(visible(&runtime), 4, "展开 A 后四行");

    let row_a = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .row_of(1)
        .expect("A 行存在");

    // A 下加一个子节点，B 由叶子变成分支。
    runtime.component_mut::<Explorer>(id).unwrap().pending = Some(vec![
        TreeNode::branch(
            1,
            "A",
            vec![
                TreeNode::leaf(2, "A1"),
                TreeNode::leaf(3, "A2"),
                TreeNode::leaf(5, "A3"),
            ],
        ),
        TreeNode::branch(4, "B", vec![TreeNode::leaf(6, "B1")]),
    ]);
    runtime.run_frame(&mut host, 0.016);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(visible(&runtime), 5, "A 保持展开：A + 三个子行 + B");
    let tree = runtime.component_mut::<Explorer>(id).unwrap().tree.as_ref().unwrap();
    assert_eq!(tree.row_of(1), Some(row_a), "同 id 的行必须复用");
    assert!(tree.row_of(5).is_some(), "新增节点补建了行");
    assert!(tree.arrow_of(4).is_some(), "叶子转分支后要有箭头");
    assert!(runtime.store().get(row_a).is_some());

    // 删掉 A：行与展开态一起消失。
    runtime.component_mut::<Explorer>(id).unwrap().pending =
        Some(vec![TreeNode::branch(4, "B", vec![TreeNode::leaf(6, "B1")])]);
    runtime.run_frame(&mut host, 0.016);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(visible(&runtime), 1, "只剩 B 一行");
    assert!(runtime.store().get(row_a).is_none(), "消失节点的行必须从 DOM 删除");

    // 同 id 的 A 再回来时是收起的：说明消失节点的展开态已被清掉。
    runtime.component_mut::<Explorer>(id).unwrap().pending = Some(vec![
        TreeNode::branch(1, "A", vec![TreeNode::leaf(2, "A1")]),
        TreeNode::branch(4, "B", vec![TreeNode::leaf(6, "B1")]),
    ]);
    runtime.run_frame(&mut host, 0.016);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(visible(&runtime), 2, "A 重新出现时保持收起");
}

#[test]
fn lazy_branch_keeps_its_arrow_until_children_arrive() {
    let mut runtime = Runtime::new(300, 300);
    let id = runtime.mount(Explorer::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let root = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .root;
    let visible = |runtime: &Runtime| {
        runtime
            .store()
            .children(root)
            .iter()
            .filter(|node| {
                runtime
                    .store()
                    .get(**node)
                    .is_some_and(|node| node.style().layout.display != Display::None)
            })
            .count()
    };

    // 子项还没加载的目录：先要有箭头。
    runtime.component_mut::<Explorer>(id).unwrap().pending = Some(vec![TreeNode::lazy(10, "dir")]);
    runtime.run_frame(&mut host, 0.016);
    runtime.run_frame(&mut host, 0.016);
    let arrow = runtime
        .component_mut::<Explorer>(id)
        .unwrap()
        .tree
        .as_ref()
        .unwrap()
        .arrow_of(10)
        .expect("懒分支必须有箭头");
    let center = runtime.store().get(arrow).expect("箭头存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert!(
        runtime.component_mut::<Explorer>(id).unwrap().expanded.contains(&10),
        "空子项的懒分支也能展开"
    );
    assert_eq!(visible(&runtime), 1, "子项没到之前只有目录一行");

    // 子项到达：展开态还在，立刻显示子行。
    runtime.component_mut::<Explorer>(id).unwrap().pending =
        Some(vec![TreeNode::branch(10, "dir", vec![TreeNode::leaf(11, "child")])]);
    runtime.run_frame(&mut host, 0.016);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(visible(&runtime), 2, "子项到达后直接展开显示");
    assert!(
        runtime
            .component_mut::<Explorer>(id)
            .unwrap()
            .tree
            .as_ref()
            .unwrap()
            .row_of(11)
            .is_some()
    );
}

#[test]
fn tabs_and_list_select_the_clicked_row() {
    let mut runtime = Runtime::new(300, 320);
    let id = runtime.mount(Nav::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (tabs_rows, list_rows) = {
        let nav = runtime.component_mut::<Nav>(id).expect("实例存在");
        let tabs = nav.tabs.as_ref().expect("选项卡已建");
        let list = nav.list.as_ref().expect("列表已建");
        ([tabs.row_root(0), tabs.row_root(1), tabs.row_root(2)], list.row_root(0))
    };
    assert!(list_rows.is_some());

    // 点第 3 个标签。
    let row = tabs_rows[2].expect("标签存在");
    let center = runtime.store().get(row).expect("标签行存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.component_mut::<Nav>(id).unwrap().selected_tab, 2);

    // 点列表第 2 行。
    let row = runtime
        .component_mut::<Nav>(id)
        .unwrap()
        .list
        .as_ref()
        .unwrap()
        .row_root(1)
        .expect("列表行存在");
    let center = runtime.store().get(row).expect("行存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.component_mut::<Nav>(id).unwrap().selected_list, Some(1));
}

#[test]
fn switch_and_radio_group_follow_clicks() {
    let mut runtime = Runtime::new(260, 220);
    let id = runtime.mount(Settings::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (switch_root, radio_rows) = {
        let settings = runtime.component_mut::<Settings>(id).expect("实例存在");
        let switch = settings.switch.expect("开关已建");
        let radios = settings.radios.as_ref().expect("单选组已建");
        (
            switch.root,
            [radios.row_root(0), radios.row_root(1), radios.row_root(2)],
        )
    };

    assert!(!runtime.component_mut::<Settings>(id).unwrap().switched);
    assert_eq!(runtime.component_mut::<Settings>(id).unwrap().selected_radio, 0);

    // 开关：点一次开、再点一次关。
    for expected in [true, false] {
        let center = runtime
            .store()
            .get(switch_root)
            .expect("开关存在")
            .layout()
            .bounds()
            .center();
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(&mut host, 0.016);
        assert_eq!(runtime.component_mut::<Settings>(id).unwrap().switched, expected);
    }

    // 单选项组：点第 2 行只切选中项，圆点跟着搬。
    let row = radio_rows[1].expect("第 2 行存在");
    let center = runtime.store().get(row).expect("行存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.component_mut::<Settings>(id).unwrap().selected_radio, 1);
}

#[test]
fn progress_and_checkbox_react_to_a_click() {
    let mut runtime = Runtime::new(260, 220);
    let id = runtime.mount(Panel::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let check_root = runtime
        .component_mut::<Panel>(id)
        .expect("实例存在")
        .check
        .expect("复选框已建")
        .root;
    let root = runtime.store().children(runtime.store().root())[0];
    assert_eq!(count_icons(runtime.store(), root), 0, "未勾选时没有勾号");

    let center = runtime
        .store()
        .get(check_root)
        .expect("复选框存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    let panel = runtime.component_mut::<Panel>(id).expect("实例存在");
    assert!(panel.checked);
    assert!((panel.progress_value - 0.75).abs() < 1e-9);
    assert_eq!(count_icons(runtime.store(), root), 1, "勾选后插入勾号");

    let center = runtime
        .store()
        .get(check_root)
        .expect("复选框存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert!(!runtime.component_mut::<Panel>(id).expect("实例存在").checked);
    assert_eq!(count_icons(runtime.store(), root), 0, "反选移除勾号");
}

#[test]
fn siblings_hit_test_to_the_right_node() {
    let mut runtime = Runtime::new(260, 120);
    let id = runtime.mount(Toolbar::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (left, right) = {
        let bar = runtime.component_mut::<Toolbar>(id).expect("实例存在");
        (bar.left, bar.right)
    };

    for (node, expected) in [(right, "右"), (left, "左")] {
        let center = runtime.store().get(node).expect("按钮存在").layout().bounds().center();
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(&mut host, 0.016);
        assert_eq!(
            runtime.component_mut::<Toolbar>(id).expect("实例存在").last,
            expected,
            "命中必须落到被点的那个兄弟"
        );
    }
}

#[test]
fn input_accepts_typing_and_reads_back() {
    let mut runtime = Runtime::new(260, 160);
    let id = runtime.mount(Form::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (field, button, echo) = {
        let form = runtime.component_mut::<Form>(id).expect("实例存在");
        (form.field, form.button, form.echo)
    };

    // 点击输入框拿焦点。
    let bounds = runtime.store().get(field).expect("输入框存在").layout().bounds();
    let center = bounds.center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    runtime.key("a", Some("a"), false, false);
    runtime.key("b", Some("b"), false, false);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(input_value(runtime.store(), field).as_deref(), Some("ab"));

    // 点确定：Component 读输入框、写标签。
    let center = runtime
        .store()
        .get(button)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(find_text(runtime.store(), echo).as_deref(), Some("你好，ab"));
}

#[test]
fn unmounting_a_widget_removes_its_subtree_and_repaints() {
    let mut runtime = Runtime::new(200, 120);
    let id = runtime.mount(Counter::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let root = runtime.store().children(runtime.store().root())[0];
    assert!(runtime.store().get(root).is_some());

    assert!(runtime.unmount(id), "实例应被移除");
    assert!(runtime.store().get(root).is_none(), "DOM 子树必须一起删除");
    assert!(!runtime.ui_mut().contains(id));

    let frame = runtime.run_frame(&mut host, 0.016);
    assert!(frame.region.is_some(), "删除旧像素必须产生重画");
}

#[derive(Default)]
struct ActionCommander {
    link: Element,
    posted: Rc<Cell<usize>>,
    timer: Rc<Cell<usize>>,
}

impl Component for ActionCommander {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.link = Link::build(cx, root, "触发").root;
        root
    }

    fn on_child_action(&mut self, _from: WidgetId, action: &mut dyn std::any::Any, cx: &mut Ctx<'_>) -> bool {
        if !matches!(action.downcast_ref::<LinkAction>(), Some(LinkAction::Clicked(_))) {
            return false;
        }
        let target = cx.widget_id();
        cx.post(RawCommand::Key {
            target,
            name: "FromAction".into(),
            text: None,
            ctrl: false,
            shift: false,
            alt: false,
        });
        cx.wake_in(0.0, 42);
        true
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Key { name, .. } if name.as_ref() == "FromAction" => {
                self.posted.set(self.posted.get() + 1);
                true
            }
            RawCommand::Timer { tag: 42, .. } => {
                self.timer.set(self.timer.get() + 1);
                true
            }
            _ => false,
        }
    }
}

#[test]
fn on_child_action_outputs_are_collected_by_flush() {
    let posted = Rc::new(Cell::new(0));
    let timer = Rc::new(Cell::new(0));
    let mut runtime = Runtime::new(240, 120);
    let id = runtime
        .mount(ActionCommander {
            posted: Rc::clone(&posted),
            timer: Rc::clone(&timer),
            ..ActionCommander::default()
        })
        .id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let link = runtime.component_mut::<ActionCommander>(id).unwrap().link;
    let center = runtime.store().get(link).unwrap().layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(posted.get(), 1, "on_child_action 里 post 的命令必须入路由");
    assert_eq!(timer.get(), 1, "on_child_action 里 wake_in 的定时器必须到期");
}
