//! 写入上下文、Widget 契约与句柄。
//!
//! 结构只在 `build` 里建一次，之后由 Widget 自己在事件 / tick 里改。`Ctx` 是唯一
//! 写入口：它填归属、校验所有权，失效与损伤由 `Dom` 在写入点直接上报。
//!
//! 所有节点参数与返回值都是 [`Element`]（不透明句柄）：业务代码拿不到 `Element`，
//! 也就不会绕过 `Ctx` 去操作节点表。

use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

use crate::dom::{
    Dom, Element, EventFlow, LayoutStyle, Node, NodeData, OverlayEntry, OverlaySpec, PrimitiveState, RawCommand, Style,
    UiEvent, VisualStyle, WidgetId,
};

use super::arena::Reserver;
use super::component::{Component, ComponentAdapter};
use super::theme::UiTheme;
use super::tree::{PendingAction, PendingMount, PendingTell, PendingUnmount, TimerRequest};

/// 命令、定时器、控制消息与向上动作的写入通道。
pub(crate) struct EffectSink<'a> {
    pub(crate) posted: &'a mut Vec<RawCommand>,
    pub(crate) timers: &'a mut Vec<TimerRequest>,
    pub(crate) tells: &'a mut Vec<PendingTell>,
    pub(crate) actions: &'a mut Vec<PendingAction>,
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
    /// 结构写入允许的目标父节点 owner 集合（自己 + 逻辑后代）。
    structure_owners: Vec<WidgetId>,
    /// 主题是共享只读句柄：控件在跨 `&mut self` 借用时用 [`Ctx::theme_shared`] 克隆，
    /// 不做整张 token 表的深拷贝。
    theme: Rc<UiTheme>,
    posted: &'a mut Vec<RawCommand>,
    timers: &'a mut Vec<TimerRequest>,
    tells: &'a mut Vec<PendingTell>,
    actions: &'a mut Vec<PendingAction>,
    mounts: &'a mut Vec<PendingMount>,
    unmounts: &'a mut Vec<PendingUnmount>,
    removed: &'a mut Vec<WidgetId>,
    reserver: Reserver,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(
        dom: &'a mut Dom,
        owner: WidgetId,
        parent: Option<WidgetId>,
        structure_owners: Vec<WidgetId>,
        theme: Rc<UiTheme>,
        effects: EffectSink<'a>,
        mounts: MountSink<'a>,
    ) -> Self {
        Self {
            dom,
            owner,
            parent,
            structure_owners,
            theme,
            posted: effects.posted,
            timers: effects.timers,
            tells: effects.tells,
            actions: effects.actions,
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

    /// 逻辑父实例（顶层 Widget 返回 `None`）。
    #[must_use]
    pub fn parent_id(&self) -> Option<WidgetId> {
        self.parent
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
        self.assert_structure_parent(parent);
        self.assert_owned(child);
        self.dom.attach(parent, child);
    }

    /// 结构写入只允许进入自己的逻辑子树（宿主可往 Card body 放节点）。
    fn assert_structure_parent(&self, parent: Element) {
        let owner = self.dom.owner_of(parent);
        debug_assert!(
            owner == Some(self.owner) || owner.is_some_and(|owner| self.structure_owners.contains(&owner)),
            "Widget 只能往自己的逻辑子树里写结构"
        );
    }

    /// 删除子树。
    ///
    /// 子树里可能挂着别的 Widget（`Ctx::mount` 的产物）：它们随结构一起消失，
    /// 实例身份交回批末清理。自己拥有的节点不在此列——重建自己的子节点不该卸载自己。
    pub fn remove(&mut self, node: Element) {
        self.assert_structure_parent(node);
        let removed = self.dom.remove_subtree(node);
        self.take_owners(removed.owners);
    }

    /// 写布局属性：只产生重排通道的失效。
    pub fn set_layout(&mut self, node: Element, layout: LayoutStyle) {
        self.assert_visual_write(node);
        self.dom.set_layout(node, layout);
    }

    /// 写视觉属性：只产生重绘通道的失效。
    pub fn set_visual(&mut self, node: Element, visual: VisualStyle) {
        self.assert_visual_write(node);
        self.dom.set_visual(node, visual.clone());
    }

    /// 文本叶子没有独立状态机，宿主只存 `root` 时允许在逻辑子树内改样式；
    /// 其它控件节点仍要求严格 owner。
    fn assert_visual_write(&self, node: Element) {
        let is_text = self
            .dom
            .get(node)
            .is_some_and(|node| node.data().kind() == crate::dom::Kind::Text);
        if is_text {
            self.assert_structure_parent(node);
        } else {
            self.assert_owned(node);
        }
    }

    /// 写既有节点的布局（工具路径：调用方明确知道这是逻辑子树内的节点）。
    pub(crate) fn set_layout_external(&mut self, node: Element, layout: LayoutStyle) {
        self.assert_structure_parent(node);
        self.dom.set_layout(node, layout);
    }

    /// 写既有节点的视觉属性（工具路径）。
    pub(crate) fn set_visual_external(&mut self, node: Element, visual: VisualStyle) {
        self.assert_structure_parent(node);
        self.dom.set_visual(node, visual);
    }

    /// 写数据。
    pub fn set_data(&mut self, node: Element, data: NodeData) {
        self.assert_owned(node);
        self.dom.set_data(node, data);
    }

    /// 写文本内容（只对 `Text` 节点生效）。
    pub fn set_text(&mut self, node: Element, text: impl Into<Arc<str>>) {
        // 文本内容没有独立状态机，宿主把 Text 句柄只存成 `root` 时允许直接改写；
        // 控件自己的 `sync` 不会重写文本，因此不会出现两份内容打架。
        self.assert_visual_write(node);
        self.dom.set_text(node, text);
    }

    /// 程序化写输入框文本（编辑真值仍是原语状态）。
    pub fn set_value(&mut self, node: Element, value: &str) {
        self.assert_owned(node);
        self.dom.set_value(node, value);
    }

    /// 程序化写滑块值。
    pub fn set_slider(&mut self, node: Element, value: f64) {
        self.assert_owned(node);
        self.dom.set_slider(node, value);
    }

    /// 把 `child` 放到 `parent` 里 `before` 之前（`None` = 末尾）。
    ///
    /// 已挂载的节点会被先摘再插，因此同一个方法兼顾插入、移动与列表重排。
    pub fn insert_before(&mut self, parent: Element, child: Element, before: Option<Element>) {
        self.assert_structure_parent(parent);
        // 子节点可以是本实例创建的普通节点，也可以是已挂在本实例逻辑子树里的控件根；
        // 只校验目标容器归属，避免把 reorder 误判成跨实例写入。
        self.dom.insert_before(parent, child, before);
    }

    /// 写入悬停提示（气泡由 Runtime 统一绘制，不是节点内容）。
    pub fn set_tooltip(&mut self, node: Element, text: Option<Arc<str>>) {
        self.assert_owned(node);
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

    /// 给直接逻辑子实例发一条控制消息；批末、目标入表后统一应用。
    pub(crate) fn tell(&mut self, target: WidgetId, msg: impl Any) {
        self.tells.push(PendingTell {
            from: self.owner,
            target,
            msg: Box::new(msg),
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

    /// 挂载任意运行时单元（框架内部：`Ctx::mount` 之外没有第二个入口）。
    pub(crate) fn mount_any(&mut self, parent: Element, mut widget: impl Widget) -> WidgetHandle {
        self.assert_structure_parent(parent);
        let id = self.reserver.reserve();
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut tells = Vec::new();
        let mut actions = Vec::new();
        let root = {
            let mut child = Ctx::new(
                self.dom,
                id,
                Some(self.owner),
                vec![id],
                Rc::clone(&self.theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    tells: &mut tells,
                    actions: &mut actions,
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
        // 子实例是本实例的逻辑后代：挂载后父级可以继续往它的容器里写结构。
        if !self.structure_owners.contains(&id) {
            self.structure_owners.push(id);
        }
        self.posted.extend(posted);
        self.timers.extend(timers);
        self.tells.extend(tells);
        self.actions.extend(actions);
        self.unmounts.extend(unmounts);
        // 先登记自己，再登记 build 期间产生的孙辈：flush 时父实例先入表。
        self.mounts.push(PendingMount {
            parent_widget: self.owner,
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
        let root = self.dom.create_detached(self.owner, NodeData::Div, Style::default());
        self.dom.push_overlay(OverlayEntry { spec, root });

        OverlayHandle { key: root, root }
    }

    /// 关掉一层浮层（连内容子树一起删）。
    pub fn close_overlay(&mut self, handle: OverlayHandle) {
        self.assert_owned(handle.root);
        if let Some(removed) = self.dom.close_overlay(handle.root) {
            self.take_owners(removed.owners);
        }
    }

    /// 把「随结构删除而消失的其它实例」移交批末清理。
    fn take_owners(&mut self, owners: Vec<WidgetId>) {
        let owner = self.owner;
        self.removed
            .extend(owners.into_iter().filter(|removed| *removed != owner));
    }

    fn assert_owned(&self, node: Element) {
        debug_assert_eq!(
            self.dom.owner_of(node),
            Some(self.owner),
            "Widget 只能写自己创建/拥有的节点"
        );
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

    /// 解释一条控制消息；返回是否消费。业务组件保持默认拒绝。
    fn apply_msg(&mut self, _msg: &mut dyn Any, _cx: &mut Ctx<'_>) -> bool {
        false
    }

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

/// 宿主 / markup 对控件根节点的样式覆盖消息。
#[derive(Debug, Clone)]
pub(crate) struct StyleMsg {
    pub(crate) layout: LayoutStyle,
    pub(crate) visual: VisualStyle,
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
}
