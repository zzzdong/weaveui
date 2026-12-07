//! 逻辑实例树：跨帧存活的 Widget、逻辑父子、根节点与主题。
//!
//! 顶层实例挂在 `roots`；内嵌实例由 `Ctx::mount` 发号，批末由 [`WidgetTree::flush`]
//! 写入 `children`。逻辑父子只在这里维护；视觉父子、样式与几何仍归 `Dom`。

use crate::dom::{Dom, Element, EventFlow, RawCommand, UiEvent, WidgetId};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

use super::arena::{Arena, Reserver};
use super::ctx::{Channels, Ctx, EffectSink, MountSink, PendingEdit};
use super::theme::UiTheme;

/// 一次定时请求。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimerRequest {
    /// 到期命令的落点，始终是请求方实例。
    pub target: WidgetId,
    /// 距现在的秒数；负数按 0 处理。
    pub delay: f64,
    /// 请求方自定义标签，用来区分同一 Widget 的多个定时行为。
    pub tag: u64,
}

/// 一条待投递给父实例的类型化动作。
pub struct PendingAction {
    /// 发出方实例。
    pub from: WidgetId,
    /// 类型擦除后的业务动作。
    pub action: Box<dyn Any>,
}

impl std::fmt::Debug for PendingAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingAction")
            .field("from", &self.from)
            .finish_non_exhaustive()
    }
}

/// 单轮 flush 允许应用的向上动作轮数，防止 `on_child_action` 自激。
const MAX_ACTION_ROUNDS: usize = 8;

/// 一条待入表的子 Widget 挂载请求。
pub struct PendingMount {
    /// 逻辑父 Widget（发号时的发出方）。
    pub parent_widget: WidgetId,
    /// DOM 挂载点，归 `parent_widget` 所有。
    pub parent_node: Element,
    /// 已发号的子实例身份。
    pub id: WidgetId,
    /// 子实例的 DOM 根。
    pub root: Element,
    /// 已完成 `build` 的子实例。
    pub widget: Box<dyn super::ctx::Widget>,
}

impl std::fmt::Debug for PendingMount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingMount")
            .field("parent_widget", &self.parent_widget)
            .field("parent_node", &self.parent_node)
            .field("id", &self.id)
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

/// 一条批末卸载请求。
#[derive(Debug, Clone, Copy)]
pub struct PendingUnmount {
    /// 要卸载的实例。
    pub id: WidgetId,
    /// 该实例的 DOM 根。
    pub root: Element,
}

/// 一次命令 / tick / 主题同步的产物。
#[derive(Debug, Default)]
pub struct CommandOutcome {
    /// 是否消费；命令路由里表示「停止冒泡」。
    pub consumed: bool,
    /// 追加的命令（下一轮处理）。
    pub commands: Vec<RawCommand>,
    /// 定时请求。
    pub timers: Vec<TimerRequest>,
    /// 批末挂载请求。
    pub mounts: Vec<PendingMount>,
    /// 批末卸载请求。
    pub unmounts: Vec<PendingUnmount>,
}

struct WidgetSlot {
    widget: Box<dyn super::ctx::Widget>,
    root: Element,
    /// 逻辑父实例；顶层为 `None`。
    ///
    /// 与 `children` 在**同一批唯一写入口**（`flush` 入表 / `remove_instance`）同步维护。
    /// 缓存父边是为了让 `parent_of` 从 O(n) 反查降到 O(1)：命令冒泡、事件派发与
    /// 每帧 tick 都在热路径上用它，而不变式由 `parent_of` 的 debug 断言兜底。
    parent: Option<WidgetId>,
    /// 逻辑子实例，顺序即挂载顺序。
    children: Vec<WidgetId>,
}

/// 逻辑实例树：跨帧存活的 Widget 实例、逻辑父子、根节点与主题。
///
/// 视觉父子与归属仍由 `Dom` 维护；这里只回答实例身份、生命周期与逻辑组合。
pub struct WidgetTree {
    widgets: Arena<WidgetSlot>,
    /// 顶层挂载顺序即绘制与命令顺序。
    roots: Vec<WidgetId>,
    /// 主题已变：下一帧对所有实例做一次幂等 `sync`。
    theme_dirty: bool,
    /// 主题是**共享只读**的：派发期只做引用计数克隆，不复制 token 表。
    theme: Rc<UiTheme>,
    /// 共享副作用通道（编辑 / 剪贴板 / 邮箱 / 布局后回调）的真源。
    channels: Channels,
}

impl WidgetTree {
    /// 空树。
    #[must_use]
    pub fn new() -> Self {
        Self {
            widgets: Arena::new(),
            roots: Vec::new(),
            theme_dirty: false,
            theme: Rc::new(UiTheme::default()),
            channels: Channels::new(),
        }
    }

    /// 共享副作用通道（写入端句柄）。
    #[must_use]
    pub(crate) fn channels(&self) -> Channels {
        self.channels.clone()
    }

    /// 跨线程消息枢纽（Runtime / 平台层注册唤醒用）。
    #[must_use]
    pub(crate) fn mailbox_hub(&self) -> Arc<super::mailbox::MailboxHub> {
        Arc::clone(&self.channels.mailbox)
    }

    /// 取走本帧排队的编辑动作。
    #[must_use]
    pub(crate) fn take_edits(&self) -> Vec<PendingEdit> {
        self.channels.edits.borrow_mut().drain(..).collect()
    }

    /// 取走本帧排队的剪贴板文本。
    #[must_use]
    pub(crate) fn take_clipboard(&self) -> Vec<String> {
        self.channels.clipboard.borrow_mut().drain(..).collect()
    }

    /// 取走全部待派发的跨线程消息（帧首调用一次）。
    #[must_use]
    pub(crate) fn take_messages(&self) -> Vec<(WidgetId, Box<dyn Any + Send>)> {
        self.channels.mailbox.take()
    }

    /// 取走并去重本帧请求布局后回调的实例（保持请求顺序）。
    #[must_use]
    pub(crate) fn take_after_layout_requests(&self) -> Vec<WidgetId> {
        let requests = std::mem::take(&mut *self.channels.after_layout.borrow_mut());
        let mut seen: Vec<WidgetId> = Vec::new();
        for id in requests {
            if !seen.contains(&id) {
                seen.push(id);
            }
        }
        seen
    }

    /// 当前主题（只读借用）。
    #[must_use]
    pub fn theme(&self) -> &UiTheme {
        &self.theme
    }

    /// 共享主题句柄：派发期需要跨越 `&mut self` 借用时用克隆句柄，不做深拷贝。
    #[must_use]
    pub(crate) fn theme_shared(&self) -> Rc<UiTheme> {
        Rc::clone(&self.theme)
    }

    /// 切换主题：下一帧让所有保留式 Widget 幂等重写自己的节点。
    pub fn set_theme(&mut self, theme: UiTheme) {
        self.theme = Rc::new(theme);
        self.theme_dirty = true;
    }

    /// 取走「主题已变」标记。
    pub(crate) fn take_theme_dirty(&mut self) -> bool {
        std::mem::take(&mut self.theme_dirty)
    }

    /// 发号器：派发期也能给内嵌 Widget 分配真 id。
    pub(crate) fn reserver(&self) -> Reserver {
        self.widgets.reserver()
    }

    /// 预留一个顶层实例 id（构建在调用方完成，因为需要 `&mut Dom`）。
    pub(crate) fn alloc_widget(&mut self) -> WidgetId {
        self.widgets.reserver().reserve()
    }

    /// 把构建完成的顶层实例入表并挂到根列表。
    pub(crate) fn insert_widget(&mut self, id: WidgetId, widget: Box<dyn super::ctx::Widget>, root: Element) {
        let placed = self.widgets.insert_reserved(
            id,
            WidgetSlot {
                widget,
                root,
                parent: None,
                children: Vec::new(),
            },
        );
        debug_assert!(placed, "预留 id 必须仍有效");
        self.roots.push(id);
    }

    /// 批末提交挂载 / 卸载：此时当前 Widget 不再被实例表借出。
    ///
    /// `removed` 只负责报告「DOM 已经被删除的实例」；它不参与逻辑父子推导。
    pub(crate) fn flush(
        &mut self,
        dom: &mut Dom,
        mounts: Vec<PendingMount>,
        unmounts: Vec<PendingUnmount>,
        removed: Vec<WidgetId>,
        actions: Vec<PendingAction>,
    ) {
        let mut mounts = mounts;
        let mut unmounts = unmounts;
        let mut removed = removed;
        let mut actions = actions;
        for _ in 0..MAX_ACTION_ROUNDS {
            for owner in std::mem::take(&mut removed) {
                self.remove_owner_cascade(dom, owner);
            }
            for request in std::mem::take(&mut unmounts) {
                self.unmount_recursive(dom, request.id, request.root);
            }
            for mount in std::mem::take(&mut mounts) {
                // 同批里先 mount 后 remove 父子树的场景：DOM 根已经被删，实例不能再入表，
                // 否则会留下一个永远收 tick/命令但没有任何节点的悬挂 Widget。
                if !dom.contains(mount.root) || !self.widgets.contains(mount.parent_widget) {
                    continue;
                }
                let placed = self.widgets.insert_reserved(
                    mount.id,
                    WidgetSlot {
                        widget: mount.widget,
                        root: mount.root,
                        parent: Some(mount.parent_widget),
                        children: Vec::new(),
                    },
                );
                if placed && let Some(parent) = self.widgets.get_mut(mount.parent_widget) {
                    parent.children.push(mount.id);
                }
            }
            if actions.is_empty() {
                return;
            }
            for action in std::mem::take(&mut actions) {
                self.apply_action(dom, action, &mut mounts, &mut unmounts, &mut removed, &mut actions);
            }
        }
        debug_assert!(actions.is_empty(), "向上动作轮数超过上限，可能存在自激");
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_action(
        &mut self,
        dom: &mut Dom,
        mut action: PendingAction,
        mounts: &mut Vec<PendingMount>,
        unmounts: &mut Vec<PendingUnmount>,
        removed: &mut Vec<WidgetId>,
        actions: &mut Vec<PendingAction>,
    ) {
        let Some(parent) = self.parent_of(action.from) else {
            return;
        };
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let scope = self.dispatch_scope(parent);
        let grandparent = self.parent_of(parent);
        let channels = self.channels();
        let Some(slot) = self.widgets.get_mut(parent) else {
            return;
        };
        let root = slot.root;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut new_mounts = Vec::new();
        let mut new_unmounts = Vec::new();
        let mut new_removed = Vec::new();
        let mut new_actions = Vec::new();
        let mut cx = Ctx::new(
            dom,
            parent,
            grandparent,
            root,
            scope,
            theme,
            EffectSink {
                posted: &mut posted,
                timers: &mut timers,
                actions: &mut new_actions,
                channels,
            },
            MountSink {
                mounts: &mut new_mounts,
                unmounts: &mut new_unmounts,
                removed: &mut new_removed,
                reserver,
            },
        );
        slot.widget.on_child_action(action.from, &mut *action.action, &mut cx);
        mounts.extend(new_mounts);
        unmounts.extend(new_unmounts);
        removed.extend(new_removed);
        actions.extend(new_actions);
    }

    /// 主题变化：按逻辑后序（子先父）让每个实例幂等重写自己的节点。
    ///
    /// 子先父保证宿主 / XML 的样式覆盖在控件基线之后落地：控件 `sync` 只重算自己的
    /// 托管字段，宿主随后重放 XML 声明，最终值以覆盖为准。
    pub(crate) fn sync_widgets(&mut self, dom: &mut Dom, theme: &Rc<UiTheme>) -> Vec<(WidgetId, CommandOutcome)> {
        let mut order = Vec::new();
        for id in self.roots.clone() {
            self.collect_logical_order(id, &mut order);
        }
        order.reverse();
        let mut out = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        for id in order {
            self.sync_one(
                id,
                dom,
                theme,
                &mut out,
                &mut mounts,
                &mut unmounts,
                &mut removed,
                &mut actions,
            );
        }
        self.flush(dom, mounts, unmounts, removed, actions);
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_one(
        &mut self,
        id: WidgetId,
        dom: &mut Dom,
        theme: &Rc<UiTheme>,
        out: &mut Vec<(WidgetId, CommandOutcome)>,
        all_mounts: &mut Vec<PendingMount>,
        all_unmounts: &mut Vec<PendingUnmount>,
        all_removed: &mut Vec<WidgetId>,
        all_actions: &mut Vec<PendingAction>,
    ) {
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let scope = self.dispatch_scope(id);
        let channels = self.channels();
        let Some(slot) = self.widgets.get_mut(id) else {
            return;
        };
        let root = slot.root;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                root,
                scope,
                Rc::clone(theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    actions: &mut actions,
                    channels,
                },
                MountSink {
                    mounts: &mut mounts,
                    unmounts: &mut unmounts,
                    removed: &mut removed,
                    reserver,
                },
            );
            slot.widget.sync(&mut cx);
        }
        all_mounts.extend(mounts);
        all_unmounts.extend(unmounts);
        all_removed.extend(removed);
        all_actions.extend(actions);
        if !posted.is_empty() || !timers.is_empty() {
            out.push((
                id,
                CommandOutcome {
                    consumed: false,
                    commands: posted,
                    timers,
                    mounts: Vec::new(),
                    unmounts: Vec::new(),
                },
            ));
        }
    }

    /// 逻辑父实例；顶层返回 `None`。
    ///
    /// 读缓存的父边（O(1)）；debug 下校验它与 `children` 仍一致，防止两处写入漂移。
    #[must_use]
    pub(crate) fn parent_of(&self, id: WidgetId) -> Option<WidgetId> {
        let parent = self.widgets.get(id)?.parent;
        debug_assert!(
            parent.is_none_or(|parent| self.widgets.get(parent).is_some_and(|slot| slot.children.contains(&id))),
            "WidgetTree 的 parent 缓存与 children 失同步"
        );
        parent
    }

    fn collect_logical_order(&self, id: WidgetId, out: &mut Vec<WidgetId>) {
        // 逻辑边只由 `flush` 入表与 `remove_instance` 维护，树无环且子表不重复，
        // 因此不需要逐节点做 `out.contains` 去重（O(n²)）；调用方也不会传入已有前缀。
        out.push(id);
        if let Some(slot) = self.widgets.get(id) {
            for child in slot.children.clone() {
                self.collect_logical_order(child, out);
            }
        }
    }

    fn subtree_ids(&self, id: WidgetId) -> Vec<WidgetId> {
        let mut out = Vec::new();
        self.collect_logical_order(id, &mut out);
        out
    }

    /// 派发期的写入授权作用域。
    ///
    /// 只有 `Ctx::assert_write` / `open_overlay_for` 的 debug 断言需要它；release 下
    /// 写入权检查被编译掉，逐派发枚举整棵逻辑子树纯属浪费。结构操作（卸载 / 浮层级联）
    /// 仍直接用 [`Self::subtree_ids`]。
    #[cfg(debug_assertions)]
    fn dispatch_scope(&self, id: WidgetId) -> Vec<WidgetId> {
        self.subtree_ids(id)
    }

    #[cfg(not(debug_assertions))]
    fn dispatch_scope(&self, _id: WidgetId) -> Vec<WidgetId> {
        Vec::new()
    }

    fn remove_instance(&mut self, id: WidgetId) {
        if let Some(parent) = self.widgets.get(id).and_then(|slot| slot.parent)
            && let Some(slot) = self.widgets.get_mut(parent)
        {
            slot.children.retain(|child| *child != id);
        }
        self.widgets.remove(id);
        self.roots.retain(|root_id| *root_id != id);
    }

    /// 卸载一个实例：先摘逻辑子树与其浮层，再删 DOM 子树。
    ///
    /// 逻辑父子以 `WidgetTree` 为准；DOM 只负责视觉子树和损伤。
    pub(crate) fn unmount_recursive(&mut self, dom: &mut Dom, id: WidgetId, root: Element) {
        self.remove_owner_cascade(dom, id);
        // 实例可能在本批更早的 `removed` 里就已被摘掉（结构先删），给定根仍要兜底移除。
        dom.remove_subtree(root);
    }

    /// 结构已删除的实例：级联关闭它的浮层，移除它的逻辑子树与残留 DOM 根。
    ///
    /// `Ctx::remove` 只删了 DOM 主树；浮层是独立根、`mount_hidden` 的持有根也挂在
    /// 主树根下，它们都不在被删子树里。这里按**归属**补收，否则会留下关不掉的浮层
    /// （`OverlayDismiss` 回投给已卸载实例）与永不释放的隐藏根。
    fn remove_owner_cascade(&mut self, dom: &mut Dom, id: WidgetId) {
        // 同批 `removed` 里通常包含整棵子树的多个 owner；上层先处理过它之后，
        // 后面的 id 已不在表里，直接跳过（避免对同一棵大树反复做 O(n) 展开）。
        if !self.widgets.contains(id) {
            return;
        }
        let mut owners = self.subtree_ids(id);
        self.close_overlays_for(dom, &mut owners);
        for owner in owners {
            if let Some(root) = self.root_of(owner) {
                dom.remove_subtree(root);
            }
            self.remove_instance(owner);
        }
        self.roots.retain(|root_id| *root_id != id);
    }

    /// 关闭归属于 `owners` 的浮层，并把浮层内容里的其它实例并入 `owners`。
    ///
    /// 嵌套浮层要迭代到不再发现新的 owner：关掉一层可能露出它内容里挂的另一层。
    fn close_overlays_for(&mut self, dom: &mut Dom, owners: &mut Vec<WidgetId>) {
        let mut closed: Vec<Element> = Vec::new();
        loop {
            let roots: Vec<Element> = dom
                .overlays()
                .iter()
                .filter(|entry| !closed.contains(&entry.root))
                .filter(|entry| dom.owner_of(entry.root).is_some_and(|owner| owners.contains(&owner)))
                .map(|entry| entry.root)
                .collect();
            if roots.is_empty() {
                break;
            }
            for root in roots {
                closed.push(root);
                if let Some(removed) = dom.close_overlay(root) {
                    for owner in removed.owners {
                        for descendant in self.subtree_ids(owner) {
                            if !owners.contains(&descendant) {
                                owners.push(descendant);
                            }
                        }
                    }
                }
            }
        }
    }

    /// 处理一条命令。
    pub(crate) fn handle_command(
        &mut self,
        id: WidgetId,
        command: &RawCommand,
        dom: &mut Dom,
    ) -> Option<CommandOutcome> {
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let scope = self.dispatch_scope(id);
        let channels = self.channels();
        let slot = self.widgets.get_mut(id)?;
        let root = slot.root;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        let consumed = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                root,
                scope,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    actions: &mut actions,
                    channels,
                },
                MountSink {
                    mounts: &mut mounts,
                    unmounts: &mut unmounts,
                    removed: &mut removed,
                    reserver,
                },
            );
            slot.widget.on_command(command, &mut cx)
        };
        self.flush(dom, mounts, unmounts, removed, actions);
        Some(CommandOutcome {
            consumed,
            commands: posted,
            timers,
            mounts: Vec::new(),
            unmounts: Vec::new(),
        })
    }

    /// 把一条节点级事件交给指定实例。
    pub(crate) fn handle_event(&mut self, id: WidgetId, event: &UiEvent, dom: &mut Dom) -> Option<CommandOutcome> {
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let scope = self.dispatch_scope(id);
        let channels = self.channels();
        let slot = self.widgets.get_mut(id)?;
        let root = slot.root;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        let flow = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                root,
                scope,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    actions: &mut actions,
                    channels,
                },
                MountSink {
                    mounts: &mut mounts,
                    unmounts: &mut unmounts,
                    removed: &mut removed,
                    reserver,
                },
            );
            slot.widget.on_event(event, &mut cx)
        };
        self.flush(dom, mounts, unmounts, removed, actions);
        Some(CommandOutcome {
            consumed: flow == EventFlow::Handled,
            commands: posted,
            timers,
            mounts: Vec::new(),
            unmounts: Vec::new(),
        })
    }

    /// 把一条跨线程消息直落归属实例（不冒泡）。
    ///
    /// 返回 `None` 表示落点已卸载：消息按句柄失效契约静默丢弃。
    /// `msg` 以 `&mut dyn Any` 交给实例，接收方按类型认领。
    pub(crate) fn handle_message(&mut self, id: WidgetId, msg: &mut dyn Any, dom: &mut Dom) -> Option<CommandOutcome> {
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let scope = self.dispatch_scope(id);
        let channels = self.channels();
        let slot = self.widgets.get_mut(id)?;
        let root = slot.root;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        let consumed = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                root,
                scope,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    actions: &mut actions,
                    channels,
                },
                MountSink {
                    mounts: &mut mounts,
                    unmounts: &mut unmounts,
                    removed: &mut removed,
                    reserver,
                },
            );
            slot.widget.on_message(msg, &mut cx)
        };
        self.flush(dom, mounts, unmounts, removed, actions);
        Some(CommandOutcome {
            consumed,
            commands: posted,
            timers,
            mounts: Vec::new(),
            unmounts: Vec::new(),
        })
    }

    /// 执行一个实例的布局后回调（`relayout` 之后、渲染之前）。
    ///
    /// 返回 `None` 表示实例已卸载或本帧没有请求。
    pub(crate) fn handle_after_layout(&mut self, id: WidgetId, dom: &mut Dom) -> Option<CommandOutcome> {
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let scope = self.dispatch_scope(id);
        let channels = self.channels();
        let slot = self.widgets.get_mut(id)?;
        let root = slot.root;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                root,
                scope,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    actions: &mut actions,
                    channels,
                },
                MountSink {
                    mounts: &mut mounts,
                    unmounts: &mut unmounts,
                    removed: &mut removed,
                    reserver,
                },
            );
            slot.widget.after_layout(&mut cx);
        }
        self.flush(dom, mounts, unmounts, removed, actions);
        Some(CommandOutcome {
            consumed: false,
            commands: posted,
            timers,
            mounts: Vec::new(),
            unmounts: Vec::new(),
        })
    }

    /// 推进所有实例的帧动画 / 轮询。
    pub(crate) fn tick(&mut self, dt: f64, dom: &mut Dom) -> Vec<(WidgetId, CommandOutcome)> {
        let ids: Vec<WidgetId> = self.widgets.keys().collect();
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let mut out = Vec::new();
        for id in ids {
            let parent = self.parent_of(id);
            let scope = self.dispatch_scope(id);
            let channels = self.channels();
            let Some(slot) = self.widgets.get_mut(id) else {
                continue;
            };
            let root = slot.root;
            let mut posted = Vec::new();
            let mut timers = Vec::new();
            let mut mounts = Vec::new();
            let mut unmounts = Vec::new();
            let mut removed = Vec::new();
            let mut actions = Vec::new();
            {
                let mut cx = Ctx::new(
                    dom,
                    id,
                    parent,
                    root,
                    scope,
                    Rc::clone(&theme),
                    EffectSink {
                        posted: &mut posted,
                        timers: &mut timers,
                        actions: &mut actions,
                        channels,
                    },
                    MountSink {
                        mounts: &mut mounts,
                        unmounts: &mut unmounts,
                        removed: &mut removed,
                        reserver: reserver.clone(),
                    },
                );
                slot.widget.tick(dt, &mut cx);
            }
            self.flush(dom, mounts, unmounts, removed, actions);
            if !posted.is_empty() || !timers.is_empty() {
                out.push((
                    id,
                    CommandOutcome {
                        consumed: false,
                        commands: posted,
                        timers,
                        mounts: Vec::new(),
                        unmounts: Vec::new(),
                    },
                ));
            }
        }
        out
    }

    /// 该 id 是否仍指向一个存活实例。
    #[must_use]
    pub fn contains(&self, id: WidgetId) -> bool {
        self.widgets.contains(id)
    }

    /// 按 id 取回组件本体（宿主驱动业务状态用）。
    #[must_use]
    pub fn component_mut<T: super::component::Component>(&mut self, id: WidgetId) -> Option<&mut T> {
        let slot = self.widgets.get_mut(id)?;
        let any: &mut dyn Any = &mut *slot.widget;
        any.downcast_mut::<super::component::ComponentAdapter<T>>()
            .map(super::component::ComponentAdapter::component_mut)
    }

    /// 实例的 DOM 根。
    #[must_use]
    pub fn root_of(&self, id: WidgetId) -> Option<Element> {
        self.widgets.get(id).map(|slot| slot.root)
    }

    /// 从实例沿父链向上收集身份（叶子在前）。
    #[must_use]
    pub fn widget_chain(&self, id: WidgetId) -> Vec<WidgetId> {
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(id) = current {
            chain.push(id);
            current = self.parent_of(id);
        }
        chain
    }

    /// 顶层实例列表（挂载顺序）。
    #[must_use]
    pub fn roots(&self) -> &[WidgetId] {
        &self.roots
    }

    /// 实例总数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.widgets.len()
    }

    /// 是否没有实例。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.widgets.is_empty()
    }

    /// 某个节点能否作为拖动源；不能拖动时返回 `None`。
    #[must_use]
    pub fn drag_payload(&self, id: WidgetId, node: Element) -> Option<crate::dom::DragPayload> {
        self.widgets.get(id)?.widget.drag_payload_at(node)
    }

    /// 某个节点能否接住该负载。
    #[must_use]
    pub fn accepts_drop(&self, id: WidgetId, node: Element, payload: &crate::dom::DragPayload) -> bool {
        self.widgets
            .get(id)
            .is_some_and(|slot| slot.widget.accepts_drop_at(node, payload))
    }
}

impl Default for WidgetTree {
    fn default() -> Self {
        Self::new()
    }
}
