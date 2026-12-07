//! 浮层控件：右键菜单、Dialog、模态键盘、浮层归属与 dismiss。

#![allow(unused_imports)]

mod common;

use common::*;
use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::*;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::*;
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

/// 模态对话框里的输入框必须能收到键盘：焦点陷阱只能拦「模态外」的按键。
struct ModalInputHost {
    field: Option<Input>,
}

impl Component for ModalInputHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let dialog = Dialog::build(cx, root, "确认");
        let field = Input::build(cx, dialog.body, "输入");
        dialog.open(cx);
        self.field = Some(field);
        root
    }
}

#[test]
fn modal_input_receives_keyboard() {
    let mut runtime = Runtime::new(480, 320);
    let id = runtime.mount(ModalInputHost { field: None }).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);

    let field = runtime
        .component_mut::<ModalInputHost>(id)
        .expect("宿主存在")
        .field
        .as_ref()
        .expect("输入框存在")
        .root;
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
    assert_eq!(runtime.focused(), Some(field), "点击模态内的输入框应聚焦");

    runtime.key("A", Some("a"), false, false);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(
        input_value(runtime.store(), field).as_deref(),
        Some("a"),
        "模态遮罩不能吞掉送往模态内输入框的按键"
    );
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

/// 程序化上下文菜单：免触发器、`open_at` 定点开层、选中上报给挂载者。
#[derive(Default)]
struct ContextMenuHost {
    root: Element,
    menu: Option<MenuItem>,
    selected: Vec<usize>,
}

impl Component for ContextMenuHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.create(NodeData::Div);
        cx.set_layout(
            self.root,
            LayoutStyle {
                width: Length::px(300.0),
                height: Length::px(200.0),
                ..LayoutStyle::default()
            },
        );
        self.menu = Some(MenuItem::build_context(cx, &["复制", "粘贴"]));
        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::ContextClick { .. } = command {
            let Some(menu) = &self.menu else {
                return false;
            };
            menu.open_at(cx, 80.0, 60.0);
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
        if let Some(MenuItemAction::Selected(index)) = action.downcast_ref::<MenuItemAction>() {
            self.selected.push(*index);
            return true;
        }
        false
    }
}

#[test]
fn context_menu_opens_without_a_trigger_and_reports_selection() {
    let mut runtime = Runtime::new(320, 200);
    let id = runtime.mount(ContextMenuHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 0, "隐藏根不产生任何浮层");

    // 右键宿主：open_at 在窗口逻辑坐标开层，不需要任何可见触发器。
    runtime.secondary_down(10.0, 10.0);
    runtime.secondary_up(10.0, 10.0);
    runtime.run_frame(&mut host, 0.016);
    assert_eq!(runtime.store().overlays().len(), 1, "上下文菜单在指定坐标打开");

    let row = runtime
        .component_mut::<ContextMenuHost>(id)
        .expect("宿主存在")
        .menu
        .as_ref()
        .expect("菜单存在")
        .item_root(0)
        .expect("第一项存在");
    let row_center = runtime.store().get(row).expect("行节点存在").layout().bounds().center();
    runtime.pointer_down(row_center.x, row_center.y);
    runtime.pointer_up(row_center.x, row_center.y);
    runtime.run_frame(&mut host, 0.016);

    let state = runtime.component_mut::<ContextMenuHost>(id).expect("宿主存在");
    assert_eq!(state.selected, vec![0], "选中动作经 on_child_action 上报给挂载者");
    assert!(runtime.store().overlays().is_empty(), "选中后菜单关闭");
}
