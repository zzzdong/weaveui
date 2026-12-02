//! 值句柄统一 `handle()`：任意控件都能用实例 id 开浮层、按句柄卸载。

use weaveui::dom::{DismissPolicy, Element, NodeData, OverlaySpec, RawCommand};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::{
    Alert, AlertTheme, Avatar, Badge, Breadcrumb, Button, ButtonVariant, Card, Center, Checkbox, Collapse, Column,
    Component, ControlTone, Ctx, Dialog, Divider, Empty, Grid, InputNumber, Link, List, Loading, MenuBar, MenuItem,
    Message, Pagination, Progress, RadioGroup, Row, Scroll, Select, Slider, Space, Statistic, Steps, Switch, Tabs,
    TabsTheme, Tag, Text, TextField, Tree, TreeNode, VirtualList, WidgetHandle,
};

/// 把所有公开控件建一遍，确认 `handle()` 给出真实且互不相同的实例 id。
#[derive(Default)]
struct AllHandles {
    root: Element,
    handles: Vec<WidgetHandle>,
}

impl Component for AllHandles {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.div();
        let parent = self.root;
        let items = ["甲", "乙"];
        let mut push = |handle: WidgetHandle| self.handles.push(handle);

        push(Text::build(cx, parent, "文本", Default::default()).handle());
        push(Button::build(cx, parent, "按钮").handle());
        push(Column::build(cx, parent, 4.0).handle());
        push(Row::build(cx, parent, 4.0).handle());
        push(Center::build(cx, parent).handle());
        push(Space::build(cx, parent, weaveui::dom::FlexDirection::Row, 4.0).handle());
        push(Grid::build(cx, parent, &[]).handle());
        push(Scroll::build(cx, parent, 100.0, 60.0).handle());
        push(Divider::build(cx, parent).handle());
        push(Tag::build(cx, parent, "标签", ControlTone::Primary).handle());
        push(Progress::build(cx, parent, 0.5).handle());
        push(Checkbox::build(cx, parent, "勾选", true).handle());
        push(Switch::build(cx, parent, true).handle());
        push(RadioGroup::build(cx, parent, &items, 0).handle());
        push(Tabs::build(cx, parent, &items, 0, TabsTheme::Normal).handle());
        push(List::build(cx, parent, &items, Some(0)).handle());
        push(VirtualList::build(cx, parent, &items, 20.0, 60.0).handle());
        push(Tree::build(cx, parent, vec![TreeNode::leaf(1, "节点")]).handle());
        push(Select::build(cx, parent, &items, Some(0)).handle());
        push(MenuItem::build(cx, parent, "菜单", &items).handle());
        push(MenuBar::build(cx, parent, 28.0, &[("文件", &items)]).handle());
        push(Slider::build(cx, parent, 0.0, 10.0, 5.0).handle());
        push(TextField::build(cx, parent, "输入").handle());
        push(InputNumber::build(cx, parent, 1.0, 0.0, 2.0, 1.0).handle());
        push(Loading::build(cx, parent, "加载").handle());
        push(Alert::build(cx, parent, AlertTheme::Info, "提示").handle());
        push(Avatar::build(cx, parent, "张", 32.0).handle());
        push(Badge::build(cx, parent, Some(3)).handle());
        push(Breadcrumb::build(cx, parent, &items).handle());
        push(Card::build(cx, parent, "卡片").handle());
        push(Collapse::build(cx, parent, "折叠", false).handle());
        push(Empty::build(cx, parent, "空").handle());
        push(Link::build(cx, parent, "链接").handle());
        push(Pagination::build(cx, parent, 3).handle());
        push(Statistic::build(cx, parent, "指标", "1").handle());
        push(Steps::build(cx, parent, &items, 0).handle());
        push(Dialog::build(cx, parent, "对话框").handle());
        push(Message::show(cx, "消息", 5.0).handle());

        // 次级变体也走同一个 accessor。
        let secondary = Button::build(cx, parent, "次级");
        secondary.set_variant(cx, ButtonVariant::Outline);
        push(secondary.handle());

        self.root
    }
}

#[test]
fn every_value_handle_reports_its_instance() {
    let mut runtime = Runtime::new(400, 300);
    let id = runtime.mount(AllHandles::default()).id;
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);

    let handles = runtime.component_mut::<AllHandles>(id).unwrap().handles.clone();
    assert_eq!(handles.len(), 39, "37 个公开控件 + Dialog + Message");
    let mut ids = std::collections::HashSet::new();
    for handle in handles {
        assert!(ids.insert(handle.id), "两个控件拿到了同一个实例 id");
        assert_ne!(handle.root, Element::default(), "句柄必须带真实根节点");
        assert!(runtime.store().get(handle.root).is_some());
    }
}

/// 任意控件都可以做浮层 owner：卸载控件时浮层按归属级联关闭。
#[derive(Default)]
struct ControlOverlayHost {
    button: Option<Button>,
}

impl Component for ControlOverlayHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.div();
        let button = Button::build(cx, root, "卸载按钮与浮层");
        let handle = button.handle();
        let overlay = cx.open_overlay_for(
            handle.id,
            OverlaySpec::anchored(handle.root)
                .fit_content()
                .dismiss(DismissPolicy::None),
        );
        cx.create_child(overlay.root, NodeData::Div);
        self.button = Some(button);
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if !self.button.as_ref().is_some_and(|button| button.handle().root == *key) {
            return false;
        }
        cx.unmount(self.button.take().expect("按钮存在").handle());
        true
    }
}

#[test]
fn a_control_handle_can_own_an_overlay() {
    let mut runtime = Runtime::new(300, 200);
    let id = runtime.mount(ControlOverlayHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 1.0 / 60.0);
    assert_eq!(runtime.store().overlays().len(), 1, "浮层归属普通 Button 实例");
    let overlay_root = runtime.store().overlays()[0].root;

    let button = runtime
        .component_mut::<ControlOverlayHost>(id)
        .unwrap()
        .button
        .as_ref()
        .unwrap()
        .handle()
        .root;
    let bounds = runtime.store().get(button).unwrap().layout().bounds();
    let (x, y) = (
        bounds.min_x() + bounds.width() / 2.0,
        bounds.min_y() + bounds.height() / 2.0,
    );
    runtime.pointer_down(x, y);
    runtime.run_frame(&mut host, 1.0 / 60.0);
    runtime.pointer_up(x, y);
    runtime.run_frame(&mut host, 1.0 / 60.0);

    assert!(runtime.store().overlays().is_empty(), "卸载 owner 时浮层级联关闭");
    assert!(runtime.store().get(overlay_root).is_none());
}

/// 编译期守卫：`handle()` 对所有值句柄都可见，且返回 Copy 的完整句柄。
#[test]
fn handle_is_copy_and_keeps_root() {
    fn assert_copy(handle: WidgetHandle) -> WidgetHandle {
        let copy = handle;
        let _ = handle;
        copy
    }
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(AllHandles::default()).id;
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
    let handles = runtime.component_mut::<AllHandles>(id).unwrap().handles.clone();
    let first = assert_copy(handles[0]);
    assert_eq!(first.root, handles[0].root);
}
