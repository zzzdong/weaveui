//! TDesign 命名的新控件：构建、布局与关键交互的最小闭环。

use weaveui::dom::{Display, Dom, Element, EventFlow, LayoutStyle, NodeData, RawCommand, VisualStyle};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::{
    Alert, AlertTheme, Avatar, Badge, Breadcrumb, Card, Collapse, Component, Ctx, Empty, Link, Pagination, Space,
    Statistic, Steps, Tabs, TabsTheme,
};

#[derive(Default)]
struct Gallery {
    alert: Option<Alert>,
    avatar: Option<Avatar>,
    badge: Option<Badge>,
    breadcrumb: Option<Breadcrumb>,
    card: Option<Card>,
    empty: Option<Empty>,
    link: Option<Link>,
    pagination: Option<Pagination>,
    steps: Option<Steps>,
    tabs: Option<Tabs>,
    collapse: Option<Collapse>,
    roots: Vec<Element>,
}

impl Component for Gallery {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.width = weaveui::dom::Length::px(480.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        self.alert = Some(Alert::build(cx, root, AlertTheme::Info, "信息"));
        self.avatar = Some(Avatar::build(cx, root, "张三", 32.0));
        self.badge = Some(Badge::build(cx, root, Some(3)));
        self.breadcrumb = Some(Breadcrumb::build(cx, root, &["首页", "详情"]));
        self.card = Some(Card::build(cx, root, "卡片"));
        self.empty = Some(Empty::build(cx, root, "暂无数据"));
        self.link = Some(Link::build(cx, root, "链接"));
        self.pagination = Some(Pagination::build(cx, root, 5));
        self.steps = Some(Steps::build(cx, root, &["开始", "中间", "完成"], 1));
        self.tabs = Some(Tabs::build(cx, root, &["首页", "发现", "我的"], 1, TabsTheme::Normal));
        self.collapse = Some(Collapse::build(cx, root, "折叠", true));
        let _ = Space::build(cx, root, weaveui::dom::FlexDirection::Row, 8.0);
        let _ = Statistic::build(cx, root, "访问量", "1024");

        self.roots = vec![
            self.alert.as_ref().expect("告警存在").root,
            self.avatar.as_ref().expect("头像存在").root,
            self.badge.as_ref().expect("徽标存在").root,
            self.breadcrumb.as_ref().expect("面包屑存在").root,
            self.card.as_ref().expect("卡片存在").root,
            self.empty.as_ref().expect("空状态存在").root,
            self.link.as_ref().expect("链接存在").root,
            self.pagination.as_ref().expect("分页存在").root,
            self.steps.as_ref().expect("步骤条存在").root,
            self.tabs.as_ref().expect("选项卡存在").root,
            self.collapse.as_ref().expect("折叠面板存在").root,
        ];
        root
    }

    fn on(&mut self, event: &weaveui::dom::UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        for flow in [
            self.link.as_mut().expect("链接存在").on_event(event, cx),
            self.pagination.as_mut().expect("分页存在").on_event(event, cx),
            self.collapse.as_mut().expect("折叠存在").on_event(event, cx),
        ] {
            if flow == EventFlow::Handled {
                return flow;
            }
        }
        EventFlow::Pass
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if self.collapse.as_mut().expect("折叠存在").on_command(command, cx) {
            return true;
        }
        let page = self.pagination.as_ref().expect("分页存在");
        let next_page = match command {
            RawCommand::Click { key: Some(key), .. } if *key == page.prev_root() => Some(page.page().saturating_sub(1)),
            RawCommand::Click { key: Some(key), .. } if *key == page.next_root() => Some(page.page() + 1),
            _ => None,
        };
        if let Some(page_number) = next_page {
            self.pagination.as_mut().expect("分页存在").set_page(cx, page_number);
            return true;
        }
        false
    }
}

fn has_text(store: &Dom, id: Element, needle: &str) -> bool {
    let Some(node) = store.get(id) else {
        return false;
    };
    match node.data() {
        NodeData::Text { content, .. } => content.contains(needle),
        NodeData::TextInput { initial, .. } => initial.contains(needle),
        _ => store.children(id).iter().any(|child| has_text(store, *child, needle)),
    }
}

#[test]
fn tdesign_widgets_build_with_layout_and_text() {
    let mut runtime = Runtime::new(480, 480);
    let host = runtime.mount(Gallery::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let roots = runtime.component_mut::<Gallery>(host).expect("宿主存在").roots.clone();
    assert_eq!(roots.len(), 11);
    for root in roots {
        let bounds = runtime.store().get(root).expect("节点存在").layout().bounds();
        assert!(
            bounds.width() > 0.0 && bounds.height() > 0.0,
            "控件布局不能是空盒：{bounds:?}"
        );
    }
    for needle in [
        "信息",
        "张",
        "3",
        "首页",
        "卡片",
        "暂无数据",
        "链接",
        "开始",
        "完成",
        "折叠",
        "1024",
    ] {
        assert!(
            has_text(runtime.store(), runtime.store().root(), needle),
            "文案 {needle} 未进入 DOM"
        );
    }

    // TDesign normal 主题：等宽平分，选中项由构造参数决定。
    let tabs = runtime
        .component_mut::<Gallery>(host)
        .expect("宿主存在")
        .tabs
        .as_ref()
        .expect("选项卡存在");
    assert_eq!(tabs.theme(), TabsTheme::Normal);
    assert_eq!(tabs.selected(), 1);
    let first = tabs.row_root(0).expect("首项存在");
    assert!(
        runtime.store().get(first).expect("首项存在").layout().bounds().width() > 100.0,
        "normal 主题应平分整行宽度"
    );
}

#[test]
fn tdesign_interactive_widgets_update_state() {
    let mut runtime = Runtime::new(480, 480);
    let host = runtime.mount(Gallery::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let center_of =
        |runtime: &Runtime, node: Element| runtime.store().get(node).expect("节点存在").layout().bounds().center();

    // 分页：点下一页后文案跟着变。
    let next = runtime
        .component_mut::<Gallery>(host)
        .expect("宿主存在")
        .pagination
        .as_ref()
        .expect("分页存在")
        .next_root();
    let center = center_of(&runtime, next);
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    {
        let widget = runtime.component_mut::<Gallery>(host).expect("宿主存在");
        let pagination = widget.pagination.as_ref().expect("分页存在");
        assert_eq!(pagination.page(), 2, "点下一页应翻到第 2 页");
        let active = pagination.page_root(2).expect("第 2 页按钮存在");
        assert_eq!(
            runtime.store().get(active).expect("按钮存在").style().visual.color,
            weaveui::geom::Color::new(255, 255, 255, 255),
            "当前页应是反色字 + 实心品牌底"
        );
    }

    // 折叠面板：初始展开，点标题后内容变成 display: none。
    let (header, content) = {
        let widget = runtime.component_mut::<Gallery>(host).expect("宿主存在");
        let collapse = widget.collapse.as_ref().expect("折叠存在");
        (collapse.header, collapse.content)
    };
    assert!(
        runtime
            .component_mut::<Gallery>(host)
            .expect("宿主存在")
            .collapse
            .as_ref()
            .expect("折叠存在")
            .is_expanded()
    );
    let center = center_of(&runtime, header);
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert!(
        !runtime
            .component_mut::<Gallery>(host)
            .expect("宿主存在")
            .collapse
            .as_ref()
            .expect("折叠存在")
            .is_expanded()
    );
    assert_eq!(
        runtime.store().get(content).expect("内容存在").style().layout.display,
        Display::None
    );
}

#[derive(Default)]
struct PaginationHost {
    pagination: Option<Pagination>,
}

impl Component for PaginationHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.pagination = Some(Pagination::build(cx, root, 10));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let page = self.pagination.as_mut().expect("分页存在");
        let next = match command {
            RawCommand::Click { key: Some(key), .. } if *key == page.next_root() => Some(page.page() + 1),
            RawCommand::Click { key: Some(key), .. } => page.index_of(*key),
            _ => None,
        };
        if let Some(page_number) = next {
            self.pagination.as_mut().expect("分页存在").set_page(cx, page_number);
            return true;
        }
        false
    }
}

#[test]
fn pagination_slides_without_underflow() {
    let mut runtime = Runtime::new(480, 160);
    let id = runtime.mount(PaginationHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let page = runtime
        .component_mut::<PaginationHost>(id)
        .expect("宿主存在")
        .pagination
        .as_ref()
        .expect("分页存在");
    assert_eq!(page.page(), 1);
    assert!(page.page_root(1).is_some(), "首页可见");

    // 一直点下一页到末页：滑动窗口在 page < 3 与 page 接近 total 时都不能下溢。
    for _ in 0..9 {
        let next = runtime
            .component_mut::<PaginationHost>(id)
            .expect("宿主存在")
            .pagination
            .as_ref()
            .expect("分页存在")
            .next_root();
        let center = runtime
            .store()
            .get(next)
            .expect("下一页存在")
            .layout()
            .bounds()
            .center();
        runtime.pointer_down(center.x, center.y);
        runtime.pointer_up(center.x, center.y);
        runtime.run_frame(&mut no_host, 0.016);
    }
    let page = runtime
        .component_mut::<PaginationHost>(id)
        .expect("宿主存在")
        .pagination
        .as_ref()
        .expect("分页存在");
    assert_eq!(page.page(), 10);
    assert!(page.page_root(10).is_some(), "末页可见");
    assert!(page.page_root(1).is_none(), "窗口滑走后首页不可见");
}
