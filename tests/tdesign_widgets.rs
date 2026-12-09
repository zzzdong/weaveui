//! TDesign 命名的新控件：构建、布局与关键交互的最小闭环。

use weaveui::dom::{Display, Dom, Element, LayoutStyle, NodeData, RawCommand, VisualStyle};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::{
    Alert, AlertTheme, Avatar, Badge, Breadcrumb, Card, Collapse, Component, Ctx, Empty, Link, Pagination, Select,
    Space, Statistic, Steps, Tabs, TabsTheme, Tree, TreeNode,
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
    page: usize,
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
        self.page = 1;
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

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let page = self.pagination.as_ref().expect("分页存在");
        let next_page = match command {
            RawCommand::Click { key: Some(key), .. } if *key == page.prev_root() => Some(self.page.saturating_sub(1)),
            RawCommand::Click { key: Some(key), .. } if *key == page.next_root() => Some(self.page + 1),
            _ => None,
        };
        if let Some(page_number) = next_page {
            self.page = page_number.max(1);
            page.set_page(cx, self.page);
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
    let first = tabs.row_root(0).expect("首项存在");
    let second = tabs.row_root(1).expect("次项存在");
    assert_ne!(
        runtime.store().get(first).unwrap().style().visual.color,
        runtime.store().get(second).unwrap().style().visual.color,
        "构造参数选中的次项应与首项颜色不同"
    );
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
        assert_eq!(widget.page, 2, "点下一页应翻到第 2 页");
        let active = pagination.page_root(2, widget.page).expect("第 2 页按钮存在");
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
    assert_ne!(
        runtime.store().get(content).expect("内容存在").style().layout.display,
        Display::None,
        "初始展开"
    );
    let center = center_of(&runtime, header);
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut no_host, 0.016);
    assert_eq!(
        runtime.store().get(content).expect("内容存在").style().layout.display,
        Display::None
    );
}

#[derive(Default)]
struct PaginationHost {
    pagination: Option<Pagination>,
    page: usize,
}

impl Component for PaginationHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.page = 1;
        self.pagination = Some(Pagination::build(cx, root, 10));
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let page = self.pagination.as_ref().expect("分页存在");
        let next = match command {
            RawCommand::Click { key: Some(key), .. } => page.index_of(*key, self.page),
            _ => None,
        };
        if let Some(page_number) = next {
            self.page = page_number.max(1);
            page.set_page(cx, self.page);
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

    let (page, current) = {
        let host = runtime.component_mut::<PaginationHost>(id).expect("宿主存在");
        (host.pagination.as_ref().expect("分页存在").clone(), host.page)
    };
    assert_eq!(current, 1);
    assert!(page.page_root(1, current).is_some(), "首页可见");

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
    let (page, current) = {
        let host = runtime.component_mut::<PaginationHost>(id).expect("宿主存在");
        (host.pagination.as_ref().expect("分页存在").clone(), host.page)
    };
    assert_eq!(current, 10);
    assert!(page.page_root(10, current).is_some(), "末页可见");
    assert!(page.page_root(1, current).is_some(), "首页固定，交给省略号收窄中间");
    assert!(page.page_root(5, current).is_none(), "中间页被省略");

    // 左右箭头参与映射：上一页 / 下一页，边界返回 None。
    assert_eq!(page.index_of(page.prev_root(), 10), Some(9));
    assert_eq!(page.index_of(page.next_root(), 10), None, "末页禁用下一页");
    assert_eq!(page.index_of(page.prev_root(), 1), None, "首页禁用上一页");
    assert_eq!(page.index_of(page.next_root(), 1), Some(2));
}

#[derive(Default)]
struct BigPaginationHost {
    pagination: Option<Pagination>,
    page: usize,
}

impl Component for BigPaginationHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.page = 50;
        let pagination = Pagination::build(cx, root, 100);
        pagination.set_page(cx, self.page);
        self.pagination = Some(pagination);
        root
    }
}

#[test]
fn pagination_collapses_large_ranges_into_ellipsis() {
    let mut runtime = Runtime::new(480, 160);
    let id = runtime.mount(BigPaginationHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let page = runtime
        .component_mut::<BigPaginationHost>(id)
        .expect("宿主存在")
        .pagination
        .as_ref()
        .expect("分页存在")
        .clone();

    assert!(page.page_root(1, 50).is_some(), "首页固定");
    assert!(page.page_root(100, 50).is_some(), "末页固定");
    assert!(page.page_root(49, 50).is_some(), "当前页前一位可见");
    assert!(page.page_root(50, 50).is_some(), "当前页可见");
    assert!(page.page_root(51, 50).is_some(), "当前页后一位可见");
    assert!(page.page_root(2, 50).is_none(), "中间页被省略");

    // DOM 槽位：prev + 7 个页码槽 + next；中间两段应显示省略号。
    let slots = runtime.store().children(page.root).to_vec();
    assert_eq!(slots.len(), 9);
    let label_text = |runtime: &Runtime, slot: usize| -> String {
        let label = runtime.store().children(slots[1 + slot])[0];
        match runtime.store().get(label).expect("标签存在").data() {
            NodeData::Text { content, .. } => content.to_string(),
            other => panic!("页码标签应为文本：{other:?}"),
        }
    };
    assert_eq!(label_text(&runtime, 0), "1");
    assert_eq!(label_text(&runtime, 1), "…");
    assert_eq!(label_text(&runtime, 2), "49");
    assert_eq!(label_text(&runtime, 3), "50");
    assert_eq!(label_text(&runtime, 4), "51");
    assert_eq!(label_text(&runtime, 5), "…");
    assert_eq!(label_text(&runtime, 6), "100");
}

/// 选项集 / 展开态在运行期可整体替换：宿主不必把选项拼进 XML 模板。
#[derive(Default)]
struct DynamicItemsHost {
    tabs: Option<Tabs>,
    select: Option<Select>,
    tree: Option<Tree>,
}

impl Component for DynamicItemsHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);

        let tabs = Tabs::build(cx, root, &["一"], 0, TabsTheme::Normal);
        tabs.set_items(cx, &["甲", "乙", "丙"]);
        self.tabs = Some(tabs);

        let select = Select::build(cx, root, &["旧"], None);
        select.set_items(cx, &["红", "绿", "蓝"]);
        select.select(cx, 1);
        self.select = Some(select);

        let tree = Tree::build(cx, root, vec![TreeNode::branch(1, "根", vec![TreeNode::leaf(2, "子")])]);
        tree.set_expanded(cx, &[1]);
        self.tree = Some(tree);

        root
    }
}

#[test]
fn set_items_and_expanded_state_replace_contents_at_runtime() {
    let mut runtime = Runtime::new(480, 320);
    let id = runtime.mount(DynamicItemsHost::default()).id;
    let mut no_host = NoHost::default();
    runtime.run_frame(&mut no_host, 0.016);

    let (tabs, select, tree) = {
        let host = runtime.component_mut::<DynamicItemsHost>(id).expect("宿主存在");
        (
            host.tabs.clone().expect("选项卡存在"),
            host.select.clone().expect("下拉存在"),
            host.tree.clone().expect("树存在"),
        )
    };

    assert_eq!(tabs.index_of(tabs.row_root(2).expect("第三项存在")), Some(2));
    assert_eq!(tabs.row_root(3), None, "旧的单项页签已被替换");

    let label = runtime.store().children(select.root)[0];
    match runtime.store().get(label).expect("触发器文案存在").data() {
        NodeData::Text { content, .. } => assert_eq!(content.as_ref(), "绿", "选中项写回触发器"),
        other => panic!("触发器文案应为文本：{other:?}"),
    }
    assert_eq!(select.option_at(select.option_root(2).expect("第三项存在")), Some(2));
    assert_eq!(select.option_root(3), None, "旧的单项选项已被替换");

    assert_eq!(tree.expanded_ids(), vec![1], "set_expanded 写入唯一真源");
    assert!(tree.is_expanded(1));
    assert!(tree.row_of(2).is_some(), "展开后子行可见");

    for needle in ["甲", "乙", "丙", "绿", "子"] {
        assert!(
            has_text(runtime.store(), runtime.store().root(), needle),
            "文案 {needle} 未进入 DOM"
        );
    }
    assert!(
        !has_text(runtime.store(), runtime.store().root(), "旧"),
        "旧选项文本必须从 DOM 移除"
    );
}
