//! 保留式 Component 的最小闭环：build 一次 → 点击改状态 → 直接改 DOM → 局部重绘。

use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::{
    DismissPolicy, Display, Dom, EditAction, Element, EventFlow, FontSpec, GridTrackSize, LayoutStyle, Length,
    NodeData, OverlaySpec, Placement, PrimitiveState, RawCommand, Style, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::ControlTone;
use weaveui::widget::{
    Button, Checkbox, Column, Component, Ctx, Dialog, Divider, Grid, Input, InputNumber, List, Loading, MenuBar,
    MenuBarAction, MenuItem, MenuItemAction, Message, MessageAction, Progress, RadioGroup, Row, Scroll, Select, Slider,
    Switch, Tabs, TabsTheme, Tag, Text, Tree, TreeNode, WidgetHandle,
};

#[derive(Default)]
struct Counter {
    count: usize,
    title: Element,
    button: Element,
}

impl Component for Counter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(8.0);
        layout.width = weaveui::dom::Length::px(160.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.title = Text::build(cx, root, "0", FontSpec::default()).root;
        self.button = Button::build(cx, root, "点我").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if *key != self.button {
            return false;
        }
        self.count += 1;
        cx.set_text(self.title, self.count.to_string());
        true
    }
}

#[derive(Default)]
struct Form {
    field: Element,
    echo: Element,
    button: Element,
}

impl Component for Form {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(8.0);
        layout.width = weaveui::dom::Length::px(220.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.field = Input::build(cx, root, "名字").root;
        self.echo = Text::build(cx, root, "", FontSpec::default()).root;
        self.button = Button::build(cx, root, "确定").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if *key != self.button {
            return false;
        }
        let value = cx.value(self.field).unwrap_or_default();
        cx.set_text(self.echo, format!("你好，{value}"));
        true
    }
}

fn input_value(store: &Dom, node: Element) -> Option<String> {
    match &store.get(node)?.state().primitive {
        PrimitiveState::TextInput(input) => Some(input.value()),
        _ => None,
    }
}

fn number_value(runtime: &Runtime, input: Element) -> f64 {
    input_value(runtime.store(), input)
        .and_then(|text| text.trim().parse().ok())
        .expect("数字输入框文本可解析")
}

fn find_text(store: &Dom, root: Element) -> Option<String> {
    let node = store.get(root)?;
    if let NodeData::Text { content, .. } = node.data() {
        return Some(content.to_string());
    }
    store.children(root).iter().find_map(|child| find_text(store, *child))
}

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
        self.tree = Some(Tree::build(
            cx,
            root,
            vec![
                TreeNode::branch(1, "A", vec![TreeNode::leaf(2, "A1"), TreeNode::leaf(3, "A2")]),
                TreeNode::leaf(4, "B"),
            ],
        ));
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
            Some(weaveui::widget::TreeAction::Selected(id)) => {
                self.selected = Some(*id);
                true
            }
            None => false,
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
struct NestedGrandchild {
    root: Element,
}

impl Component for NestedGrandchild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        self.root
    }
}

#[derive(Default)]
struct NestedChild {
    root: Element,
    inner: Element,
    button: Element,
    grandchild: Option<WidgetHandle>,
    clicks: usize,
}

impl Component for NestedChild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.width = Length::px(120.0);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
        self.button = Button::build(cx, self.root, "子按钮").root;
        self.inner = cx.create_child(self.root, NodeData::Div);
        self.grandchild = Some(cx.mount(self.inner, NestedGrandchild::default()));
        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if *key != self.button {
            return false;
        }
        self.clicks += 1;
        cx.post_to_parent(RawCommand::TextChanged {
            target: cx.widget_id(),
            key: self.root,
            value: "clicked".into(),
        });
        true
    }
}

#[derive(Default)]
struct NestedHost {
    root: Element,
    slot: Element,
    child: Option<WidgetHandle>,
    notices: usize,
    /// 下一帧 tick 时删掉挂子实例的节点（验证结构删除会清理实例表）。
    drop_slot: bool,
}

impl Component for NestedHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(8.0);
        layout.width = Length::px(200.0);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, visual);
        self.slot = cx.create_child(self.root, NodeData::Div);
        self.child = Some(cx.mount(self.slot, NestedChild::default()));
        self.root
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        if self.drop_slot {
            self.drop_slot = false;
            cx.remove(self.slot);
        }
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::TextChanged { key, .. } = command else {
            return false;
        };
        if command.target() != cx.widget_id() || Some(*key) != self.child.map(|child| child.root) {
            return false;
        }
        self.notices += 1;
        true
    }
}

fn nested_handles(runtime: &mut Runtime, host: WidgetId) -> (WidgetHandle, WidgetHandle, Element, Element) {
    let (child, slot) = {
        let widget = runtime.component_mut::<NestedHost>(host).expect("宿主存在");
        (widget.child.expect("子 Component 已挂载"), widget.slot)
    };
    let (grandchild, inner) = {
        let widget = runtime.component_mut::<NestedChild>(child.id).expect("子实例存在");
        (widget.grandchild.expect("孙辈已挂载"), widget.inner)
    };
    (child, grandchild, slot, inner)
}

#[test]
fn nested_widgets_mount_beneath_parent_and_notify_parent() {
    let mut runtime = Runtime::new(260, 220);
    let host = runtime.mount(NestedHost::default());
    let (child, grandchild, slot, inner) = nested_handles(&mut runtime, host.id);
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    assert_eq!(runtime.store().parent_of(child.root), Some(slot));
    assert_eq!(runtime.store().parent_of(grandchild.root), Some(inner));
    assert_eq!(
        runtime.ui_mut().widget_chain(child.id),
        vec![child.id, host.id],
        "子 Component 的祖先链应包含父实例"
    );
    assert_eq!(
        runtime.ui_mut().widget_chain(grandchild.id),
        vec![grandchild.id, child.id, host.id]
    );
    assert_eq!(runtime.ui_mut().len(), 4, "宿主 + 子 + 孙 + 按钮控件实例");

    let button = runtime
        .component_mut::<NestedChild>(child.id)
        .expect("子实例存在")
        .button;
    let center = runtime
        .store()
        .get(button)
        .expect("按钮存在")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);

    assert_eq!(
        runtime
            .component_mut::<NestedChild>(child.id)
            .expect("子实例存在")
            .clicks,
        1
    );
    assert_eq!(
        runtime.component_mut::<NestedHost>(host.id).expect("宿主存在").notices,
        1,
        "子 Component 应通过 post_to_parent 通知父级"
    );
}

#[test]
fn unmounting_parent_removes_nested_instances() {
    let mut runtime = Runtime::new(260, 220);
    let host = runtime.mount(NestedHost::default());
    let (child, grandchild, _, _) = nested_handles(&mut runtime, host.id);
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    assert!(runtime.unmount(host.id));
    assert!(!runtime.ui_mut().contains(child.id));
    assert!(!runtime.ui_mut().contains(grandchild.id));
    assert!(runtime.store().get(child.root).is_none());
    assert!(runtime.store().get(grandchild.root).is_none());
    assert_eq!(runtime.ui_mut().len(), 0);
}

#[test]
fn removing_a_node_that_carries_a_widget_cleans_the_instance() {
    // 结构删除有两个入口：`unmount_widget`（上面那条）和控件自己 `cx.remove`。
    // 后者此前只删 DOM，实例表会留下 `root` 已失效的悬挂项；这里钉住闭环。
    let mut runtime = Runtime::new(260, 220);
    let host = runtime.mount(NestedHost::default());
    let (child, grandchild, slot, _) = nested_handles(&mut runtime, host.id);
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(runtime.ui_mut().len(), 4, "宿主 + 子 + 孙 + 按钮控件实例");

    runtime
        .component_mut::<NestedHost>(host.id)
        .expect("宿主存在")
        .drop_slot = true;
    runtime.run_frame(&mut no_host, 0.016);

    assert!(!runtime.store().contains(slot), "节点随结构删除消失");
    assert!(!runtime.ui_mut().contains(child.id), "子实例不能悬挂");
    assert!(!runtime.ui_mut().contains(grandchild.id), "孙实例也不能悬挂");
    assert_eq!(runtime.ui_mut().len(), 1, "只剩宿主实例");
    assert!(runtime.ui_mut().contains(host.id));
}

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

#[derive(Default)]
struct OverlayOnBuild;

impl Component for OverlayOnBuild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.open_overlay(OverlaySpec::centered());
        root
    }
}

#[test]
fn unmount_closes_overlays_owned_by_the_widget() {
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(OverlayOnBuild).id;
    assert_eq!(runtime.store().overlays().len(), 1);
    assert!(runtime.unmount(id));
    assert!(runtime.store().overlays().is_empty(), "浮层是独立根，卸载必须显式收掉");
}

#[derive(Default)]
struct ReversedNumber {
    number: Option<InputNumber>,
}

impl Component for ReversedNumber {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.number = Some(InputNumber::build(cx, root, 15.0, 10.0, 0.0, 0.0));
        root
    }
}

#[test]
fn input_number_accepts_a_reversed_range_without_panicking() {
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(ReversedNumber::default()).id;
    let input = runtime
        .component_mut::<ReversedNumber>(id)
        .unwrap()
        .number
        .as_ref()
        .unwrap()
        .input_root();
    assert_eq!(number_value(&runtime, input), 10.0, "反向量程按升序夹取");
}

#[derive(Default)]
struct GapRow {
    a: Element,
    b: Element,
}

impl Component for GapRow {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let layout = LayoutStyle {
            width: Length::px(100.0),
            direction: weaveui::dom::FlexDirection::Row,
            justify_content: weaveui::dom::JustifyContent::SpaceBetween,
            gap: weaveui::geom::Size::new(10.0, 0.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(root, layout);
        let item = LayoutStyle {
            width: Length::px(20.0),
            ..LayoutStyle::default()
        };
        self.a = cx.div_in(root);
        self.b = cx.div_in(root);
        cx.set_layout(self.a, item);
        cx.set_layout(self.b, item);
        Button::build(cx, self.a, "A");
        Button::build(cx, self.b, "B");
        root
    }
}

#[test]
fn space_between_accounts_for_the_row_gap() {
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(GapRow::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let (a_id, b_id) = {
        let row = runtime.component_mut::<GapRow>(id).unwrap();
        (row.a, row.b)
    };
    let a = runtime.store().get(a_id).unwrap().layout().bounds();
    let b = runtime.store().get(b_id).unwrap().layout().bounds();
    assert!((a.x0 - 0.0).abs() < 0.5, "首项贴左边：{a:?}");
    assert!((b.x0 - 80.0).abs() < 0.5, "gap 不能把末项推出容器：{b:?}");
}

#[derive(Default)]
struct GridHost {
    cells: [Element; 3],
}

impl Component for GridHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| layout.width = Length::px(200.0));
        let grid = Grid::build(cx, root, &[GridTrackSize::Px(60.0), GridTrackSize::Fr(1.0)]).with_gap(cx, 8.0, 4.0);
        for cell in &mut self.cells {
            *cell = cx.create_child(grid.root, NodeData::Div);
        }
        Grid::span_all(cx, self.cells[2], 2);
        root
    }
}

#[test]
fn grid_widget_places_and_spans_cells() {
    let mut runtime = Runtime::new(240, 160);
    let id = runtime.mount(GridHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let cells = runtime.component_mut::<GridHost>(id).unwrap().cells;
    let bounds: Vec<_> = cells
        .iter()
        .map(|cell| runtime.store().get(*cell).unwrap().layout().bounds())
        .collect();
    assert!((bounds[0].x0 - 0.0).abs() < 0.5, "首列起点：{:?}", bounds[0]);
    assert!((bounds[0].width() - 60.0).abs() < 0.5, "固定列宽");
    assert!((bounds[1].x0 - 68.0).abs() < 0.5, "列间距必须计入起点");
    assert!((bounds[1].width() - 132.0).abs() < 0.5, "fr 吃掉剩余宽度");
    assert!((bounds[2].x0 - 0.0).abs() < 0.5, "跨列项回到首列");
    assert!((bounds[2].width() - 200.0).abs() < 0.5, "跨列项占满整行");
}

#[derive(Default)]
struct ChainedHost {
    cells: [Element; 3],
}

impl Component for ChainedHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let detached = cx.create(NodeData::Div);
        self.cells[2] = detached;
        Column::build(cx, root, 0.0)
            .child(cx, |cx, column| {
                self.cells[0] = cx.create_child(column, NodeData::Div);
            })
            .child(cx, |cx, column| {
                self.cells[1] = Row::build(cx, column, 0.0).root;
            })
            .child_element(cx, detached);
        root
    }
}

#[test]
fn containers_support_chained_child_building() {
    let mut runtime = Runtime::new(200, 160);
    let handle = runtime.mount(ChainedHost::default());
    let id = handle.id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let column_root = runtime.store().children(handle.root)[0];
    let children = runtime.store().children(column_root).to_vec();
    let cells = runtime.component_mut::<ChainedHost>(id).unwrap().cells;
    assert_eq!(
        children, cells,
        "链式 child 与 child_element 都按加入顺序挂载：{children:?} vs {cells:?}"
    );
}

#[test]
fn select_probe_png() {
    if std::env::var_os("WEAVEUI_SELECT_PROBE").is_none() {
        return;
    }
    struct Probe;
    impl Component for Probe {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            let root = cx.create(NodeData::Div);
            cx.edit_layout(root, |layout| {
                layout.width = Length::px(260.0);
                layout.height = Length::px(120.0);
                layout.padding = weaveui::geom::Edges::all(20.0);
            });
            let select = Select::build(cx, root, &["Alpha option", "Beta option"], Some(0));
            select.open(cx);
            root
        }
    }
    let mut runtime = Runtime::new(260, 120);
    runtime.mount(Probe);
    runtime.run_frame(&mut NoHost::default(), 0.016);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/out");
    std::fs::create_dir_all(&dir).expect("创建目录");
    let out = dir.join("select_probe.png");
    std::fs::write(&out, runtime.frame().to_png()).expect("写 PNG");
    println!("wrote {}", out.display());
}

#[derive(Default)]
struct SizedPicker {
    select: Option<Select>,
}

impl Component for SizedPicker {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.select = Some(Select::build(cx, root, &["Alpha", "Beta"], Some(0)).with_width(cx, 240.0));
        root
    }

    fn sync(&mut self, _cx: &mut Ctx<'_>) {}
}

#[test]
fn select_width_survives_sync() {
    let mut runtime = Runtime::new(300, 160);
    let id = runtime.mount(SizedPicker::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let trigger = runtime
        .component_mut::<SizedPicker>(id)
        .unwrap()
        .select
        .as_ref()
        .unwrap()
        .root;
    let bounds = runtime.store().get(trigger).unwrap().layout().bounds();
    assert!(
        (bounds.width() - 240.0).abs() < 0.5,
        "sync 不得把宽度回滚到默认值：{bounds:?}"
    );
}

// ---- 写入权：自己的逻辑子树 ----

/// 建一个 Div 并把内部节点登记到共享槽位，供其它实例尝试越界写入。
struct Publisher {
    slot: Rc<Cell<Option<Element>>>,
}

impl Component for Publisher {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let inner = cx.create_child(root, NodeData::Div);
        self.slot.set(Some(inner));
        root
    }
}

/// 父实例写子实例的节点：合法。
struct DownWriter {
    slot: Rc<Cell<Option<Element>>>,
}

impl Component for DownWriter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.mount(
            root,
            Publisher {
                slot: Rc::clone(&self.slot),
            },
        );
        let inner = self.slot.get().expect("子实例已建");
        let layout = LayoutStyle {
            width: Length::px(120.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(inner, layout);
        root
    }
}

#[test]
fn parent_may_write_descendant_nodes() {
    let mut runtime = Runtime::new(200, 120);
    let slot = Rc::new(Cell::new(None));
    runtime.mount(DownWriter { slot: Rc::clone(&slot) });
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    assert!(slot.get().is_some(), "子节点应已建立");
}

/// 兄弟实例写对方的节点：禁止。
struct Victim {
    slot: Rc<Cell<Option<Element>>>,
}

impl Component for Victim {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let inner = cx.create_child(root, NodeData::Div);
        self.slot.set(Some(inner));
        root
    }
}

struct SiblingWriter {
    victim: Rc<Cell<Option<Element>>>,
}

impl Component for SiblingWriter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let victim = self.victim.get().expect("受害者节点已就绪");
        cx.set_layout(victim, LayoutStyle::default());
        root
    }
}

struct SiblingHost {
    victim: Rc<Cell<Option<Element>>>,
}

impl Component for SiblingHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.mount(
            root,
            Victim {
                slot: Rc::clone(&self.victim),
            },
        );
        cx.mount(
            root,
            SiblingWriter {
                victim: Rc::clone(&self.victim),
            },
        );
        root
    }
}

#[test]
#[should_panic(expected = "只能写自己逻辑子树内的节点")]
fn sibling_may_not_write_other_instance() {
    let mut runtime = Runtime::new(200, 120);
    runtime.mount(SiblingHost {
        victim: Rc::new(Cell::new(None)),
    });
}

/// 子实例写父实例的节点：禁止。
struct UpWriter {
    target: Option<Element>,
}

impl Component for UpWriter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.set_layout(self.target.expect("父节点已传入"), LayoutStyle::default());
        root
    }
}

struct UpHost;

impl Component for UpHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.mount(root, UpWriter { target: Some(root) });
        root
    }
}

#[test]
#[should_panic(expected = "只能写自己逻辑子树内的节点")]
fn child_may_not_write_ancestor_nodes() {
    let mut runtime = Runtime::new(200, 120);
    runtime.mount(UpHost);
}

// ---- 浮层控件：右键菜单与 Dialog ----

/// 点菜单行时，主树焦点必须留在输入框上（否则编辑动作无处可投）。
#[derive(Default)]
struct MenuFocusHost {
    field: Option<Input>,
    menu: Option<MenuItem>,
}

impl Component for MenuFocusHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let layout = LayoutStyle {
            direction: weaveui::dom::FlexDirection::Column,
            ..LayoutStyle::default()
        };
        cx.set_layout(root, layout);
        let field = Input::build(cx, root, "输入");
        let menu = MenuItem::build(cx, root, "菜单", &["复制", "粘贴"]);
        self.field = Some(field);
        self.menu = Some(menu);
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let (Some(field), Some(menu)) = (&self.field, &self.menu) else {
            return false;
        };
        if let RawCommand::Click { key: Some(key), .. } = command
            && *key == field.root
        {
            menu.toggle(cx);
            return true;
        }
        false
    }
}

#[test]
fn menu_row_click_keeps_the_editor_focus() {
    let mut runtime = Runtime::new(320, 200);
    let id = runtime.mount(MenuFocusHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let field = runtime
        .component_mut::<MenuFocusHost>(id)
        .unwrap()
        .field
        .as_ref()
        .unwrap()
        .root;
    let center = runtime.store().get(field).unwrap().layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.focused(), Some(field), "点输入框应拿到焦点");
    assert_eq!(runtime.store().overlays().len(), 1, "菜单应已打开");

    let row = runtime
        .component_mut::<MenuFocusHost>(id)
        .unwrap()
        .menu
        .as_ref()
        .unwrap()
        .item_root(0)
        .expect("第一项存在");
    let row_center = runtime.store().get(row).unwrap().layout().bounds().center();
    runtime.pointer_down(row_center.x, row_center.y);
    runtime.pointer_up(row_center.x, row_center.y);
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(runtime.focused(), Some(field), "点浮层内的行不得抢走主树焦点");
}

/// 程序化编辑动作：排队 → 下一帧回到派发期执行。
#[derive(Default)]
struct EditHost {
    field: Option<Input>,
    sent: bool,
}

impl Component for EditHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let field = Input::build(cx, root, "输入");
        field.set_value(cx, "abc");
        self.field = Some(field);
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let Some(field) = &self.field else {
            return false;
        };
        if self.sent {
            return false;
        }
        if let RawCommand::Click { key: Some(key), .. } = command
            && *key == field.root
        {
            cx.request_text_edit(field.root, EditAction::SelectAll);
            cx.request_text_edit(field.root, EditAction::Cut);
            self.sent = true;
            return true;
        }
        false
    }
}

#[test]
fn requested_text_edit_runs_on_the_next_frame() {
    let mut runtime = Runtime::new(320, 120);
    let id = runtime.mount(EditHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let field = runtime
        .component_mut::<EditHost>(id)
        .unwrap()
        .field
        .as_ref()
        .unwrap()
        .root;
    let center = runtime.store().get(field).unwrap().layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.focused(), Some(field));

    runtime.run_frame(&mut host, 0.016);
    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some(""),
        "全选 + 剪切后应为空"
    );
    assert_eq!(host.clipboard.as_deref(), Some("abc"), "剪切内容应写回剪贴板");
}

/// 右键 → 菜单 → 粘贴，整条链路。
#[derive(Default)]
struct PasteHost {
    field: Option<Input>,
}

impl Component for PasteHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let field = Input::build(cx, root, "输入");
        field.set_value(cx, "ab");
        self.field = Some(field);
        root
    }
}

#[test]
fn input_context_menu_pastes_from_clipboard() {
    let mut runtime = Runtime::new(320, 200);
    let id = runtime.mount(PasteHost::default()).id;
    let mut host = NoHost {
        clipboard: Some("xy".to_owned()),
        ..NoHost::default()
    };
    runtime.run_frame(&mut host, 0.016);

    let field = runtime
        .component_mut::<PasteHost>(id)
        .unwrap()
        .field
        .as_ref()
        .unwrap()
        .root;
    let center = runtime.store().get(field).unwrap().layout().bounds().center();
    runtime.secondary_down(center.x, center.y);
    runtime.secondary_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.focused(), Some(field), "右键应先接管焦点");
    assert_eq!(runtime.store().overlays().len(), 1, "右键菜单应打开");

    // 菜单第三项是「粘贴」。
    let menu_root = runtime.store().overlays()[0].root;
    let panel = runtime.store().children(menu_root)[0];
    let rows = runtime.store().children(panel).to_vec();
    let paste = rows[2];
    let paste_center = runtime.store().get(paste).unwrap().layout().bounds().center();
    runtime.pointer_down(paste_center.x, paste_center.y);
    runtime.pointer_up(paste_center.x, paste_center.y);
    runtime.run_frame(&mut host, 0.016);
    assert!(runtime.store().overlays().is_empty(), "点完菜单项应收起");
    runtime.run_frame(&mut host, 0.016);

    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some("xyab"),
        "粘贴应插入剪贴板内容"
    );
}

/// Dialog：开合是节点搬迁，内容不重建；关闭后焦点归还。
#[derive(Default)]
struct ModalHost {
    field: Option<Input>,
    dialog: Option<Dialog>,
    note: Option<Element>,
    round: u8,
}

impl Component for ModalHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let field = Input::build(cx, root, "输入");
        let dialog = Dialog::build(cx, root, "确认");
        let note = cx.create_child(
            dialog.body,
            NodeData::Text {
                content: "内容".into(),
                font: FontSpec::default(),
            },
        );
        self.field = Some(field);
        self.note = Some(note);
        self.dialog = Some(dialog);
        cx.wake_in(0.01, 7);
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Timer { tag: 7, .. } = command else {
            return false;
        };
        let Some(dialog) = &self.dialog else {
            return false;
        };
        match self.round {
            // 第一次到点只是热身：保证测试有机会先点输入框拿到焦点。
            0 => self.round = 1,
            1 => {
                dialog.open(cx);
                self.round = 2;
            }
            2 => {
                dialog.close(cx);
                self.round = 3;
            }
            _ => {}
        }
        cx.wake_in(0.01, 7);
        true
    }
}

#[test]
fn dialog_keeps_content_and_restores_focus() {
    let mut runtime = Runtime::new(400, 320);
    let id = runtime.mount(ModalHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let (field, note, body) = {
        let host_ref = runtime.component_mut::<ModalHost>(id).unwrap();
        (
            host_ref.field.as_ref().unwrap().root,
            host_ref.note.unwrap(),
            host_ref.dialog.as_ref().unwrap().body,
        )
    };
    let center = runtime.store().get(field).unwrap().layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.focused(), Some(field));

    // 定时器：打开。
    runtime.run_frame(&mut host, 0.02);
    assert!(
        runtime
            .component_mut::<ModalHost>(id)
            .unwrap()
            .dialog
            .as_ref()
            .unwrap()
            .is_open()
    );
    assert_eq!(runtime.store().overlays().len(), 1);
    assert_eq!(runtime.focused(), None, "遮罩期间主树失焦");
    assert_eq!(runtime.store().children(body), &[note], "内容仍在内容槽里");

    // 定时器：关闭。
    runtime.run_frame(&mut host, 0.02);
    assert!(
        !runtime
            .component_mut::<ModalHost>(id)
            .unwrap()
            .dialog
            .as_ref()
            .unwrap()
            .is_open()
    );
    assert!(runtime.store().overlays().is_empty());
    assert_eq!(runtime.focused(), Some(field), "关闭后焦点归还");
    assert_eq!(runtime.store().children(body), &[note], "内容未被重建");
}

// ---- 代子实例开浮层（open_overlay_for 公开） ----

/// 只认领 dismiss、不自己关层的子实例。
struct DismissTarget {
    hit: Rc<Cell<bool>>,
}

impl Component for DismissTarget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        cx.create(NodeData::Div)
    }

    fn command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        if matches!(command, RawCommand::OverlayDismiss { .. }) {
            self.hit.set(true);
            return true;
        }
        false
    }
}

/// 宿主：替子实例开一层浮层。
struct OverlayOpener {
    hit: Rc<Cell<bool>>,
}

impl Component for OverlayOpener {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let child = cx.mount(
            root,
            DismissTarget {
                hit: Rc::clone(&self.hit),
            },
        );
        let handle = cx.open_overlay_for(
            child.id,
            OverlaySpec::centered().fit_content().dismiss(DismissPolicy::Escape),
        );
        cx.create_child(handle.root, NodeData::Div);
        root
    }
}

#[test]
fn overlay_opened_for_a_child_reports_dismiss_to_that_child() {
    let mut runtime = Runtime::new(240, 160);
    let hit = Rc::new(Cell::new(false));
    runtime.mount(OverlayOpener { hit: Rc::clone(&hit) });
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1);

    runtime.key("Escape", None, false, false);
    runtime.run_frame(&mut host, 0.016);

    assert!(hit.get(), "dismiss 应回投给归属实例，而不是开层的宿主");
    assert_eq!(
        runtime.store().overlays().len(),
        1,
        "关不关由归属实例决定，框架只投递请求"
    );
}

/// 记录自己的 id，供另一个实例尝试越界开层。
struct OwnerProbe {
    slot: Rc<Cell<Option<WidgetId>>>,
}

impl Component for OwnerProbe {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.slot.set(Some(cx.widget_id()));
        cx.create(NodeData::Div)
    }
}

/// 兄弟实例：拿别人的 id 开层。
struct OverlayStranger {
    target: Rc<Cell<Option<WidgetId>>>,
}

impl Component for OverlayStranger {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        if let Some(id) = self.target.get() {
            cx.open_overlay_for(id, OverlaySpec::centered());
        }
        cx.create(NodeData::Div)
    }
}

#[test]
#[should_panic(expected = "只能代自己逻辑子树内的实例开浮层")]
fn overlay_owner_must_be_in_the_logical_subtree() {
    let mut runtime = Runtime::new(240, 160);
    let slot = Rc::new(Cell::new(None));
    runtime.mount(OwnerProbe { slot: Rc::clone(&slot) });
    runtime.run_frame(&mut NoHost::default(), 0.016);
    runtime.mount(OverlayStranger {
        target: Rc::clone(&slot),
    });
}
