//! 写入上下文、Widget 契约与句柄。
//!
//! 结构只在 `build` 里建一次，之后由 Widget 自己在事件 / tick 里改。`Ctx` 是唯一
//! 写入口：它填归属、校验所有权，失效与损伤由 `Dom` 在写入点直接上报。
//!
//! 所有节点参数与返回值都是 [`Element`]（不透明句柄）：业务代码拿不到 `Element`，
//! 也就不会绕过 `Ctx` 去操作节点表。

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::dom::{
    Dom, EditAction, Element, EventFlow, LayoutStyle, Node, NodeData, OverlayEntry, OverlaySpec, PrimitiveState,
    RawCommand, Style, UiEvent, VisualStyle, WidgetId,
};

use super::arena::Reserver;
use super::component::{Component, ComponentAdapter};
use super::mailbox::{Mailbox, MailboxHub};
use super::theme::UiTheme;
use super::tree::{PendingAction, PendingMount, PendingUnmount, TimerRequest};

/// 一条待执行的程序化编辑动作。
#[derive(Debug, Clone)]
pub(crate) struct PendingEdit {
    /// 目标输入框。
    pub(crate) target: Element,
    /// 编辑动作。
    pub(crate) action: EditAction,
}

/// 程序化编辑动作队列：控件写入，`Runtime` 帧首取走。
pub(crate) type PendingEdits = Rc<RefCell<Vec<PendingEdit>>>;

/// 写剪贴板请求队列：控件写入，`Runtime` 帧末交给宿主执行。
///
/// 与 [`Effect::Clipboard`](crate::dom::Effect::Clipboard) 同一条副作用通道，
/// 只是发起方从原语换成了组件 / 控件。
pub(crate) type PendingClipboard = Rc<RefCell<Vec<String>>>;

/// 跨实例共享的副作用通道真源：控件 / 组件写入，`Runtime` 在帧边界统一收口。
///
/// [`WidgetTree`](super::tree::WidgetTree) 是唯一持有者，派发期克隆给 `Ctx`。
/// 新增副作用通道挂进这里，派发产物同步收口四处
/// （`handle_command` / `handle_event` / `sync_one` / `tick`）。
#[derive(Clone)]
pub(crate) struct Channels {
    /// 程序化编辑动作队列。
    pub(crate) edits: PendingEdits,
    /// 写剪贴板请求队列。
    pub(crate) clipboard: PendingClipboard,
    /// 跨线程消息枢纽（一窗口一份）。
    pub(crate) mailbox: Arc<MailboxHub>,
    /// 本帧请求布局后回调的实例（派发期写入，Runtime 帧末取走）。
    pub(crate) after_layout: Rc<RefCell<Vec<WidgetId>>>,
}

impl Channels {
    pub(crate) fn new() -> Self {
        Self {
            edits: PendingEdits::default(),
            clipboard: PendingClipboard::default(),
            mailbox: Arc::new(MailboxHub::new()),
            after_layout: Rc::default(),
        }
    }
}

/// 命令、定时器与向上动作的写入通道（随一次派发临时创建）。
pub(crate) struct EffectSink<'a> {
    pub(crate) posted: &'a mut Vec<RawCommand>,
    pub(crate) timers: &'a mut Vec<TimerRequest>,
    pub(crate) actions: &'a mut Vec<PendingAction>,
    /// 共享副作用通道（本次派发期间挂进来）。
    pub(crate) channels: Channels,
}

/// 挂载 / 卸载请求与 id 发号器。
pub(crate) struct MountSink<'a> {
    pub(crate) mounts: &'a mut Vec<PendingMount>,
    pub(crate) unmounts: &'a mut Vec<PendingUnmount>,
    /// 被结构删除波及的其它 Widget 实例：批末由实例表清理，避免悬挂根节点。
    pub(crate) removed: &'a mut Vec<WidgetId>,
    pub(crate) reserver: Reserver,
}

/// 保留式 Widget 的写入上下文：**唯一**改 DOM 的入口。
pub struct Ctx<'a> {
    dom: &'a mut Dom,
    owner: WidgetId,
    parent: Option<WidgetId>,
    /// 当前实例的 DOM 根（构建期为未知，用空句柄）。
    ///
    /// 只服务于「不能删除自己根节点」的断言：删根会让实例留在实例表里却没有任何
    /// 节点可写，后续全部写入静默 no-op。
    root: Element,
    /// 结构写入允许的目标父节点 owner 集合：`owner` 沿逻辑父边向上能走到自己即可。
    ///
    /// 与 `WidgetTree` 的父边表是同一份事实；借用它而不是快照，是为了让授权检查
    /// 从「派发前枚举整棵逻辑子树」退化成「按深度向上走」，挂载也不必事后回填。
    parents: &'a mut HashMap<WidgetId, WidgetId>,
    /// 主题是共享只读句柄：控件在跨 `&mut self` 借用时用 [`Ctx::theme_shared`] 克隆，
    /// 不做整张 token 表的深拷贝。
    theme: Rc<UiTheme>,
    posted: &'a mut Vec<RawCommand>,
    timers: &'a mut Vec<TimerRequest>,
    actions: &'a mut Vec<PendingAction>,
    /// 共享副作用通道：编辑 / 剪贴板 / 邮箱 / 布局后回调。
    channels: Channels,
    mounts: &'a mut Vec<PendingMount>,
    unmounts: &'a mut Vec<PendingUnmount>,
    removed: &'a mut Vec<WidgetId>,
    reserver: Reserver,
}

impl<'a> Ctx<'a> {
    // 构造函数只被实例表与派发路径调用；参数是各副作用通道的拆分借用，聚成结构体
    // 反而会让调用点多一层解构。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        dom: &'a mut Dom,
        owner: WidgetId,
        parent: Option<WidgetId>,
        root: Element,
        parents: &'a mut HashMap<WidgetId, WidgetId>,
        theme: Rc<UiTheme>,
        effects: EffectSink<'a>,
        mounts: MountSink<'a>,
    ) -> Self {
        Self {
            dom,
            owner,
            parent,
            root,
            parents,
            theme,
            posted: effects.posted,
            timers: effects.timers,
            actions: effects.actions,
            channels: effects.channels,
            mounts: mounts.mounts,
            unmounts: mounts.unmounts,
            removed: mounts.removed,
            reserver: mounts.reserver,
        }
    }

    /// 当前实例身份。
    #[must_use]
    pub fn widget_id(&self) -> WidgetId {
        self.owner
    }

    /// 某个根节点背后的实例句柄（`root` 的归属就是实例 id）。
    ///
    /// 节点不属于任何实例时（`Grid::configure` 这类工具路径、或已卸载节点）返回
    /// `WidgetId::null()`，调用方可先看 `WidgetHandle::id.is_null()`。
    #[must_use]
    pub fn handle_of(&self, root: Element) -> WidgetHandle {
        WidgetHandle {
            id: self.owner_of(root).unwrap_or_else(WidgetId::null),
            root,
        }
    }

    /// 逻辑父实例（顶层 Widget 返回 `None`）。
    #[must_use]
    pub fn parent_id(&self) -> Option<WidgetId> {
        self.parent
    }

    /// `node` 是否落在 `root` 的 DOM 子树里（含 `root` 自身）。
    ///
    /// 多视图共存的宿主用它判断一条命令属于哪块视图，而不是靠动作名或视图顺序猜测。
    #[must_use]
    pub fn belongs_to(&self, root: Element, node: Element) -> bool {
        self.dom.belongs_to(node, root)
    }

    /// 当前主题（构建期解析成具体值）。
    #[must_use]
    pub fn theme(&self) -> &UiTheme {
        &self.theme
    }

    /// 共享主题句柄：需要在持有主题的同时调 `&mut self` 写入时用它，只做引用计数克隆。
    #[must_use]
    pub fn theme_shared(&self) -> Rc<UiTheme> {
        Rc::clone(&self.theme)
    }

    /// 新建一个**未挂载**节点，归属当前 Widget。
    pub fn create(&mut self, data: NodeData) -> Element {
        self.dom.create_detached(self.owner, data, Style::default())
    }

    /// 新建并挂到父节点末尾。
    pub fn create_child(&mut self, parent: Element, data: NodeData) -> Element {
        let id = self.create(data);
        self.append(parent, id);
        id
    }

    /// 挂到父节点末尾。
    pub fn append(&mut self, parent: Element, child: Element) {
        self.assert_write(parent);
        self.assert_write(child);
        self.dom.attach(parent, child);
    }

    /// 写入权：自己的逻辑子树（自己 + 逻辑后代）。
    ///
    /// 控件节点归属控件实例（事件 / 主题 / 定时器按归属自动到达），但宿主必须能改它——
    /// 否则每个 setter 都要退化成消息。子写父、兄弟互写仍被拒绝，避免跨实例偷改。
    fn assert_write(&self, node: Element) {
        debug_assert!(self.owns(self.dom.owner_of(node)), "Widget 只能写自己逻辑子树内的节点");
    }

    /// `owner` 是否是自己或自己的逻辑后代：沿父边向上走，深度有界。
    ///
    /// 不能按 `debug_assertions` 裁掉：`debug_assert!` 的条件在 release 下不执行，
    /// 但仍要参与类型检查；检查本身是空操作，调用不会产生运行时代码。
    fn owns(&self, owner: Option<WidgetId>) -> bool {
        let mut current = owner;
        while let Some(id) = current {
            if id == self.owner {
                return true;
            }
            current = self.parents.get(&id).copied();
        }
        false
    }

    /// 删除子树。
    ///
    /// 子树里可能挂着别的 Widget（`Ctx::mount` 的产物）：它们随结构一起消失，
    /// 实例身份交回批末清理。自己拥有的节点不在此列——重建自己的子节点不该卸载自己。
    pub fn remove(&mut self, node: Element) {
        self.assert_write(node);
        debug_assert!(node != self.root, "不能删除自己的 DOM 根；卸载组件请用 Ctx::unmount");
        let removed = self.dom.remove_subtree(node);
        self.take_owners(removed.owners);
    }

    /// 写布局属性：只产生重排通道的失效。
    pub fn set_layout(&mut self, node: Element, layout: LayoutStyle) {
        self.assert_write(node);
        self.dom.set_layout(node, layout);
    }

    /// 写视觉属性：只产生重绘通道的失效。
    pub fn set_visual(&mut self, node: Element, visual: VisualStyle) {
        self.assert_write(node);
        self.dom.set_visual(node, visual.clone());
    }

    /// 写数据。
    pub fn set_data(&mut self, node: Element, data: NodeData) {
        self.assert_write(node);
        self.dom.set_data(node, data);
    }

    /// 写文本内容（只对 `Text` 节点生效）。
    pub fn set_text(&mut self, node: Element, text: impl Into<Arc<str>>) {
        self.assert_write(node);
        self.dom.set_text(node, text);
    }

    /// 程序化写输入框文本（编辑真值仍是原语状态）。
    pub fn set_value(&mut self, node: Element, value: &str) {
        self.assert_write(node);
        self.dom.set_value(node, value);
    }

    /// 请求宿主写系统剪贴板。
    ///
    /// 自绘控件（终端画布、代码视图）没有文本编辑器可委托，必须能自己产出
    /// 与原语相同的 `Effect::Clipboard`；真正的系统调用仍由 Runtime 在帧边界执行。
    pub fn set_clipboard(&mut self, text: impl Into<String>) {
        self.channels.clipboard.borrow_mut().push(text.into());
    }

    /// 请求对某个输入框执行程序化编辑（右键菜单 / 控件联动）。
    ///
    /// 编辑需要 `Env`（剪贴板、插入符几何），只在事件派发期可用，因此这里只排队：
    /// `Runtime` 在下一帧开头把它转成 `RawEventKind::Edit` 投给该输入框，
    /// 与快捷键走同一套实现。目标当前没有焦点时静默忽略。
    pub fn request_text_edit(&mut self, node: Element, action: EditAction) {
        self.assert_write(node);
        self.channels
            .edits
            .borrow_mut()
            .push(PendingEdit { target: node, action });
    }

    /// 取本实例的跨线程消息邮箱（可克隆、可跨线程；多次取是同一个队列入口）。
    ///
    /// 把克隆交给后台线程；它们 `send` 的消息在本帧事件之后、命令之前直落本实例的
    /// [`Component::message`](super::component::Component::message)，不冒泡。
    #[must_use]
    pub fn mailbox(&self) -> Mailbox {
        Mailbox::new(Arc::clone(&self.channels.mailbox), self.owner)
    }

    /// 请求本帧布局完成后回调本实例一次（[`Component::after_layout`]）。
    ///
    /// 每帧需要都要重新请求；回调里只读几何、写像素内容，改布局属性要到下一帧生效。
    pub fn request_after_layout(&mut self) {
        self.channels.after_layout.borrow_mut().push(self.owner);
    }

    /// 程序化写滑块值。
    pub fn set_slider(&mut self, node: Element, value: f64) {
        self.assert_write(node);
        self.dom.set_slider(node, value);
    }

    /// 把 `child` 放到 `parent` 里 `before` 之前（`None` = 末尾）。
    ///
    /// 已挂载的节点会被先摘再插，因此同一个方法兼顾插入、移动与列表重排。
    pub fn insert_before(&mut self, parent: Element, child: Element, before: Option<Element>) {
        self.assert_write(parent);
        // 子节点可以是本实例创建的普通节点，也可以是已挂在本实例逻辑子树里的控件根；
        // 两者都在写入白名单内，跨实例搬运节点仍被拒绝。
        self.assert_write(child);
        self.dom.insert_before(parent, child, before);
    }

    /// 写入悬停提示（气泡由 Runtime 统一绘制，不是节点内容）。
    pub fn set_tooltip(&mut self, node: Element, text: Option<Arc<str>>) {
        self.assert_write(node);
        self.dom.set_tooltip(node, text);
    }

    /// 读滑块当前值（`SliderState` 是唯一真相）。
    #[must_use]
    pub fn slider(&self, node: Element) -> Option<f64> {
        let node = self.dom.get(node)?;
        match &node.state().primitive {
            PrimitiveState::Slider(slider) => Some(slider.value),
            _ => None,
        }
    }

    /// 读输入框当前文本（`InputState` 是唯一真相）。
    #[must_use]
    pub fn value(&self, node: Element) -> Option<String> {
        let node = self.dom.get(node)?;
        match &node.state().primitive {
            PrimitiveState::TextInput(input) => Some(input.value()),
            _ => None,
        }
    }

    /// 只读节点快照（crate 内部：业务面用 `bounds` / `kind` / `value` / `slider`）。
    #[must_use]
    pub(crate) fn node(&self, node: Element) -> Option<&Node> {
        self.dom.get(node)
    }

    /// 节点归属。
    #[must_use]
    pub fn owner_of(&self, node: Element) -> Option<WidgetId> {
        self.dom.owner_of(node)
    }

    /// 投递一条命令（下一批路由）。
    pub fn post(&mut self, command: RawCommand) {
        self.posted.push(command);
    }

    /// 向直接逻辑父实例上报一条类型化动作；批末统一投递。
    pub(crate) fn notify_parent(&mut self, action: impl Any) {
        self.actions.push(PendingAction {
            from: self.owner,
            action: Box::new(action),
        });
    }

    /// 把命令重定向给逻辑父 Widget；顶层 Widget 没有父，调用无效。
    pub fn post_to_parent(&mut self, command: RawCommand) {
        if let Some(parent) = self.parent {
            self.posted.push(command.with_target(parent));
        }
    }

    /// 在 `parent` 节点下内嵌一个子组件（组件面唯一挂载入口）。
    ///
    /// 发号当场完成，返回的句柄立即可用；实例入表推迟到本批派发结束。
    pub fn mount(&mut self, parent: Element, component: impl Component) -> WidgetHandle {
        self.mount_any(parent, ComponentAdapter::new(component))
    }

    /// 挂载任意运行时单元（框架内部：`Ctx::mount` 之外没有第二个入口）。
    pub(crate) fn mount_control(&mut self, parent: Element, widget: impl Widget) -> WidgetHandle {
        self.mount_any(parent, widget)
    }

    /// 挂载一个只持有浮层 / 定时器的实例；主树里只留一个零尺寸隐藏根。
    pub(crate) fn mount_hidden(&mut self, widget: impl Widget) -> WidgetHandle {
        let holder = self.create(crate::dom::NodeData::Div);
        let mut layout = crate::dom::LayoutStyle::default();
        layout.display = crate::dom::Display::None;
        self.set_layout(holder, layout);
        let root = self.dom.root();
        self.dom.attach(root, holder);
        self.mount_any(holder, widget)
    }

    /// 在 `parent` 下挂一个隐藏持有根，并让子实例的逻辑父级是 `owner`。
    ///
    /// 供“管理型”控件（如 `MessageHost`）使用：实例在逻辑上是 `owner` 的子级，
    /// 关闭 / 动作会回投给 `owner`；DOM 上仍挂在调用方的子树里，随其一起删除。
    pub(crate) fn mount_hidden_under(&mut self, parent: Element, owner: WidgetId, widget: impl Widget) -> WidgetHandle {
        let holder = self.create(crate::dom::NodeData::Div);
        let mut layout = crate::dom::LayoutStyle::default();
        layout.display = crate::dom::Display::None;
        self.set_layout(holder, layout);
        self.append(parent, holder);
        self.mount_any_for(holder, owner, widget)
    }

    /// 挂载任意运行时单元（框架内部：`Ctx::mount` 之外没有第二个入口）。
    pub(crate) fn mount_any(&mut self, parent: Element, widget: impl Widget) -> WidgetHandle {
        self.mount_any_for(parent, self.owner, widget)
    }

    /// `mount_any` 的显式父实例版本：结构挂在 `parent` 下，逻辑父级是 `parent_widget`。
    fn mount_any_for(&mut self, parent: Element, parent_widget: WidgetId, mut widget: impl Widget) -> WidgetHandle {
        self.assert_write(parent);
        debug_assert!(
            parent_widget == self.owner || self.owns(Some(parent_widget)),
            "只能把子实例挂到自己的逻辑子树内"
        );
        let id = self.reserver.reserve();
        // 父边在发号当场登记：子实例立刻成为本实例的逻辑后代，宿主在同一个 build 里
        // 写它（以及它自己再挂的孙辈）的节点都合法，不必等批末入表后再回填授权集合。
        self.parents.insert(id, parent_widget);
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut actions = Vec::new();
        let root = {
            let mut child = Ctx::new(
                self.dom,
                id,
                Some(parent_widget),
                Element::default(),
                &mut *self.parents,
                Rc::clone(&self.theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    actions: &mut actions,
                    channels: self.channels.clone(),
                },
                MountSink {
                    mounts: &mut mounts,
                    unmounts: &mut unmounts,
                    removed: &mut *self.removed,
                    reserver: self.reserver.clone(),
                },
            );
            widget.build(&mut child)
        };
        self.dom.attach(parent, root);
        self.posted.extend(posted);
        self.timers.extend(timers);
        self.actions.extend(actions);
        self.unmounts.extend(unmounts);
        // 先登记自己，再登记 build 期间产生的孙辈：flush 时父实例先入表。
        self.mounts.push(PendingMount {
            parent_widget,
            parent_node: parent,
            id,
            root,
            widget: Box::new(widget),
        });
        self.mounts.extend(mounts);
        WidgetHandle { id, root }
    }

    /// 批末卸载一个子 Widget（连它的 DOM 子树与后代实例）。
    pub fn unmount(&mut self, handle: WidgetHandle) {
        // 纵深防御：unmount 是破坏性写操作，与 remove / open_overlay_for 等写入口
        // 保持一致的 owner 校验；句柄字段虽然 pub，但理论上应来自 `mount_control`
        // 返回值或 `handle_of` 取到的合法后代实例。
        debug_assert!(
            self.owns(Some(handle.id)),
            "unmount 只能卸载自己逻辑子树内的实例（id={:?} 不属于 owner {:?}）",
            handle.id,
            self.owner,
        );
        self.unmounts.push(PendingUnmount {
            id: handle.id,
            root: handle.root,
        });
    }

    /// 请求 delay 秒后收到一条 RawCommand::Timer { tag }（同 tag 重复请求会覆盖到期时刻）。
    ///
    /// 到期命令始终回到请求它的实例，不会被外层挂载者接管。
    pub fn wake_in(&mut self, delay: f64, tag: u64) {
        self.timers.push(TimerRequest {
            target: self.owner,
            delay: delay.max(0.0),
            tag,
        });
    }

    /// 开一层浮层：独立根（已归属当前 Widget），内容由调用方往 root 里建。
    pub fn open_overlay(&mut self, spec: OverlaySpec) -> OverlayHandle {
        self.open_overlay_for(self.owner, spec)
    }

    /// 代**自己的逻辑子树内**的实例开一层浮层。
    ///
    /// 归属（`owner`）写进浮层根，决定三件事：
    ///
    /// 1. `OverlayDismiss` 回投给该实例（不是调用方）；
    /// 2. 该实例卸载时浮层级联关闭；
    /// 3. 浮层内容的写入权按该实例的逻辑子树校验。
    ///
    /// `owner` 取 `WidgetHandle::id`（`mount` 的返回值）或任意控件句柄的
    /// `handle(cx).id`，必须是自己或自己的逻辑后代，否则 debug 下 panic。
    /// 典型用法是宿主替子控件开下拉 / 菜单，而把「关不关」的决定权留在子控件手里；
    /// 自己开层用
    /// [`Ctx::open_overlay`]。
    pub fn open_overlay_for(&mut self, owner: WidgetId, spec: OverlaySpec) -> OverlayHandle {
        debug_assert!(
            owner == self.owner || self.owns(Some(owner)),
            "只能代自己逻辑子树内的实例开浮层"
        );
        let root = self.dom.create_detached(owner, NodeData::Div, Style::default());
        self.dom.push_overlay(OverlayEntry { spec, root });

        OverlayHandle { key: root, root, owner }
    }

    /// 关掉一层浮层（连内容子树一起删）。
    ///
    /// 浮层根自身的归属实例不在「随结构删除而消失」之列：关层删的是浮层内容，
    /// 不是实例的根节点。挂在浮层内容里的子实例仍会被清理。
    pub fn close_overlay(&mut self, handle: OverlayHandle) {
        self.assert_write(handle.root);
        let overlay_owner = self.dom.owner_of(handle.root);
        if let Some(removed) = self.dom.close_overlay(handle.root) {
            let owners = removed
                .owners
                .into_iter()
                .filter(|owner| Some(*owner) != overlay_owner)
                .collect();
            self.take_owners(owners);
        }
    }

    /// 把「随结构删除而消失的其它实例」移交批末清理。
    fn take_owners(&mut self, owners: Vec<WidgetId>) {
        let owner = self.owner;
        self.removed
            .extend(owners.into_iter().filter(|removed| *removed != owner));
    }
}

/// 一个保留式界面单元：业务状态 + 句柄 + 事件。
pub trait Widget: std::any::Any + 'static {
    /// 只调用一次：建立自己的 DOM 子树并返回根节点句柄。
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;

    /// 节点级输入事件：沿 DOM 祖先链投递，返回是否处理。
    fn on_event(&mut self, _event: &UiEvent, _cx: &mut Ctx<'_>) -> EventFlow {
        EventFlow::Pass
    }

    /// 幂等重写：主题 / 外部因素变化时把当前值重新写一遍。
    fn sync(&mut self, _cx: &mut Ctx<'_>) {}

    /// 处理语义命令；返回是否消费。
    fn on_command(&mut self, _cmd: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        false
    }

    /// 每帧推进（动画 / 轮询）。
    fn tick(&mut self, _dt: f64, _cx: &mut Ctx<'_>) {}

    /// 收到跨线程消息（[`Ctx::mailbox`] 的投递）；返回是否处理。
    ///
    /// 消息在帧内事件之后、命令之前直落归属实例，不冒泡；返回 `false`（未认领）
    /// 的消息静默丢弃。消息不携带失效语义：这里直写 DOM，失效由写入点上报。
    fn on_message(&mut self, _msg: &mut dyn Any, _cx: &mut Ctx<'_>) -> bool {
        false
    }

    /// 本帧请求的布局后回调（[`Ctx::request_after_layout`]）。
    ///
    /// 在 `relayout` 之后、渲染之前执行，此时 `bounds()` 已可用；只读几何、写
    /// 像素内容，改布局属性要到下一帧生效。
    fn after_layout(&mut self, _cx: &mut Ctx<'_>) {}

    /// 处理直接逻辑子实例上报的动作；返回是否消费。
    fn on_child_action(&mut self, _from: WidgetId, _action: &mut dyn Any, _cx: &mut Ctx<'_>) -> bool {
        false
    }

    /// 这个节点能否作为拖动源；返回负载即可拖。
    fn drag_payload_at(&self, _node: Element) -> Option<crate::dom::DragPayload> {
        None
    }

    /// 这个节点能否接住该负载（拖放目标按命中节点判定）。
    fn accepts_drop_at(&self, _node: Element, _payload: &crate::dom::DragPayload) -> bool {
        false
    }
}

/// 子控件的句柄：id 用于命令寻址，root 用于插入 DOM。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetHandle {
    /// 实例身份。
    pub id: WidgetId,
    /// 根节点。
    pub root: Element,
}

/// 一层浮层的句柄。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayHandle {
    /// 浮层身份（关闭命令与栈序判定用）。
    pub key: Element,
    /// 内容根；往它里面建子树。
    pub root: Element,
    /// 归属实例：`OverlayDismiss` 的落点，也是卸载级联的依据。
    pub owner: WidgetId,
}
