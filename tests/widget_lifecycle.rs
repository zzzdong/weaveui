//! 挂载 / 卸载 / 结构删除：逻辑子树、浮层级联与运行时状态收尾。

#![allow(unused_imports)]

mod common;

use common::*;
use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::*;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::*;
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

struct OverlayChildOnBuild;

impl Component for OverlayChildOnBuild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.open_overlay(OverlaySpec::centered().mask(weaveui::geom::Color::BLACK));
        root
    }
}

#[derive(Default)]
struct RemovingParent {
    child: Option<WidgetHandle>,
}

impl Component for RemovingParent {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.child = Some(cx.mount(root, OverlayChildOnBuild));
        cx.wake_in(0.05, 21);
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Timer { tag: 21, .. } = command {
            if let Some(child) = self.child.take() {
                cx.remove(child.root);
            }
            return true;
        }
        false
    }
}

#[test]
fn removing_an_owner_subtree_closes_its_overlays() {
    let mut runtime = Runtime::new(320, 240);
    runtime.mount(RemovingParent::default());
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1, "子实例开了一层浮层");

    // 父组件用 `cx.remove` 删掉子实例的根：浮层是独立根，必须按归属级联关闭，
    // 否则 `OverlayDismiss` 会投给已卸载实例，带遮罩的浮层会永久拦住整个窗口。
    runtime.run_frame(&mut host, 0.1);
    assert!(
        runtime.store().overlays().is_empty(),
        "归属实例随结构删除后，浮层必须级联关闭"
    );
}

#[derive(Default)]
struct FocusRemoval {
    field: Option<Element>,
}

impl Component for FocusRemoval {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let field = Input::build(cx, root, "名字").root;
        self.field = Some(field);
        cx.wake_in(0.05, 31);
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Timer { tag: 31, .. } = command {
            if let Some(field) = self.field.take() {
                cx.remove(field);
            }
            return true;
        }
        false
    }
}

#[test]
fn removing_the_focused_node_clears_runtime_focus() {
    let mut runtime = Runtime::new(320, 240);
    let id = runtime.mount(FocusRemoval::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let field = runtime
        .component_mut::<FocusRemoval>(id)
        .expect("宿主存在")
        .field
        .expect("输入框存在");
    let center = runtime
        .store()
        .get(field)
        .expect("输入框已布局")
        .layout()
        .bounds()
        .center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.focused(), Some(field));

    // 组件在命令里删掉带焦点的节点：结构删除不走 `Runtime::unmount`，
    // 运行时必须据 `Invalidations::removed` 收尾，否则键盘会静默失效。
    runtime.run_frame(&mut host, 0.1);
    assert!(runtime.store().get(field).is_none(), "节点已删除");
    assert_eq!(runtime.focused(), None, "删除聚焦节点必须清掉运行时焦点");

    // 焦点为空后按键应被安全丢弃，而不是投给死节点。
    runtime.key("A", Some("a"), false, false);
    runtime.run_frame(&mut host, 0.016);
}
