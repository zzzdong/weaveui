//! 逻辑实例树：跨帧存活的 Widget、逻辑父子、根节点与主题。
//!
//! 顶层实例挂在 `roots`；内嵌实例由 `Ctx::mount` 发号，批末由 [`WidgetTree::flush`]
//! 写入 `children`。逻辑父子只在这里维护；视觉父子、样式与几何仍归 `Dom`。

use crate::dom::{Dom, Element, EventFlow, RawCommand, UiEvent, WidgetId};
use std::any::Any;
use std::collections::HashMap;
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
///
/// 只包含需要「下一轮继续处理」的产物：挂载 / 卸载 / 结构删除 / 向上动作都在派发当场
/// 收口，不再从这里绕一圈。
#[derive(Debug, Default)]
pub struct CommandOutcome {
    /// 是否消费；命令路由里表示「停止冒泡」。
    pub consumed: bool,
    /// 追加的命令（下一轮处理）。
    pub commands: Vec<RawCommand>,
    /// 定时请求。
    pub timers: Vec<TimerRequest>,
}

/// 一次派发收集到的全部副作用。
///
/// 七个派发点（命令 / 事件 / 消息 / 布局后回调 / tick / 主题 sync / 向上动作）共用
/// 这一份收集结构：新增副作用通道只需改 [`WidgetTree::with_ctx`] 与 [`WidgetTree::flush`]，
/// 不必在每个派发点各补一遍。
#[derive(Default)]
struct Effects {
    posted: Vec<RawCommand>,
    timers: Vec<TimerRequest>,
    mounts: Vec<PendingMount>,
    unmounts: Vec<PendingUnmount>,
    removed: Vec<WidgetId>,
    actions: Vec<PendingAction>,
}

struct WidgetSlot {
    widget: Box<dyn super::ctx::Widget>,
    root: Element,
    /// 逻辑子实例，顺序即挂载顺序。
    children: Vec<WidgetId>,
}

/// 逻辑实例树：跨帧存活的 Widget 实例、逻辑父子、根节点与主题。
///
/// 视觉父子与归属仍由 `Dom` 维护；这里只回答实例身份、生命周期与逻辑组合。
pub struct WidgetTree {
    widgets: Arena<WidgetSlot>,
    /// 逻辑父边：`id → 父 id`（顶层实例没有条目）。
    ///
    /// 与 `WidgetSlot::children` 是同一批边，但在**发号当场**写入（`Ctx::mount_any_for`），
    /// 而不是等批末入表：这样 `Ctx` 的写入权检查可以沿父链向上走，既不需要在派发前
    /// 枚举整棵逻辑子树，也不需要挂载完成后回填授权集合。
    ///
    /// 单独存放而不是塞进 `WidgetSlot`，是因为派发期需要同时持有「实例可变借用」
    /// 与「父边只读借用」——同一个结构体里做不到，分开就能各自借用。
    parents: HashMap<WidgetId, WidgetId>,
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
            parents: HashMap::new(),
            roots: Vec::new(),
            theme_dirty: false,
            theme: Rc::new(UiTheme::default()),
            channels: Channels::new(),
        }
    }

    /// 逻辑父边表的可变借用（挂载发号时登记边、根挂载时给 `Ctx` 用）。
    pub(crate) fn parents_mut(&mut self) -> &mut HashMap<WidgetId, WidgetId> {
        &mut self.parents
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
                children: Vec::new(),
            },
        );
        debug_assert!(placed, "预留 id 必须仍有效");
        // 顶层实例没有逻辑父；清掉同一 id 上可能残留的挂载边。
        self.parents.remove(&id);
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
                    // 父边是发号当场登记的，挂载被丢弃时要一并摘掉，否则留下无效边。
                    self.parents.remove(&mount.id);
                    continue;
                }
                let placed = self.widgets.insert_reserved(
                    mount.id,
                    WidgetSlot {
                        widget: mount.widget,
                        root: mount.root,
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

    /// 把一条向上动作交给逻辑父实例；产物并回调用方的收集器（不再触发 `flush`）。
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
        // 本方法在 `flush` 内部执行：再 flush 会重入，所以只收集、由外层同一批收口。
        let Some(((), effects)) = self.with_ctx(parent, dom, |widget, cx| {
            widget.on_child_action(action.from, &mut *action.action, cx);
        }) else {
            return;
        };
        let Effects {
            // `on_child_action` 产出的命令 / 定时器目前没有出口（`flush` 不收这两类），
            // 保持既有行为；要支持「子动作里 post」需要把命令通道也接进 `flush`。
            posted: _,
            timers: _,
            mounts: new_mounts,
            unmounts: new_unmounts,
            removed: new_removed,
            actions: new_actions,
        } = effects;
        mounts.extend(new_mounts);
        unmounts.extend(new_unmounts);
        removed.extend(new_removed);
        actions.extend(new_actions);
    }

    /// 主题变化：按逻辑后序（子先父）让每个实例幂等重写自己的节点。
    ///
    /// 子先父保证宿主 / XML 的样式覆盖在控件基线之后落地：控件 `sync` 只重算自己的
    /// 托管字段，宿主随后重放 XML 声明，最终值以覆盖为准。
    pub(crate) fn sync_widgets(&mut self, dom: &mut Dom) -> Vec<(WidgetId, CommandOutcome)> {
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
        out: &mut Vec<(WidgetId, CommandOutcome)>,
        all_mounts: &mut Vec<PendingMount>,
        all_unmounts: &mut Vec<PendingUnmount>,
        all_removed: &mut Vec<WidgetId>,
        all_actions: &mut Vec<PendingAction>,
    ) {
        let Some(((), effects)) = self.with_ctx(id, dom, |widget, cx| widget.sync(cx)) else {
            return;
        };
        let Effects {
            posted,
            timers,
            mounts,
            unmounts,
            removed,
            actions,
        } = effects;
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
                },
            ));
        }
    }

    /// 逻辑父实例；顶层返回 `None`。
    ///
    /// 读父边表（O(1)）；debug 下校验它与 `children` 仍一致，防止两处写入漂移。
    #[must_use]
    pub(crate) fn parent_of(&self, id: WidgetId) -> Option<WidgetId> {
        let parent = self.parents.get(&id).copied();
        debug_assert!(
            parent.is_none_or(|parent| self.widgets.get(parent).is_some_and(|slot| slot.children.contains(&id))),
            "WidgetTree 的父边表与 children 失同步"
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

    fn remove_instance(&mut self, id: WidgetId) {
        if let Some(parent) = self.parents.remove(&id)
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
    /// 返回本批被删掉的节点（先序）：调用方据此让运行时收尾焦点 / 悬停 / 捕获等
    /// 「当前目标」指针，与 `Dom::remove_subtree` 自己报告的 `Invalidations.removed`
    /// 是同一份事实。
    pub(crate) fn unmount_recursive(&mut self, dom: &mut Dom, id: WidgetId, root: Element) -> Vec<Element> {
        let mut removed = self.remove_owner_cascade(dom, id);
        // 实例可能在本批更早的 `removed` 里就已被摘掉（结构先删），给定根仍要兜底移除。
        removed.extend(dom.remove_subtree(root).nodes);
        removed
    }

    /// 结构已删除的实例：级联关闭它的浮层，移除它的逻辑子树与残留 DOM 根。
    ///
    /// `Ctx::remove` 只删了 DOM 主树；浮层是独立根、`mount_hidden` 的持有根也挂在
    /// 主树根下，它们都不在被删子树里。这里按**归属**补收，否则会留下关不掉的浮层
    /// （`OverlayDismiss` 回投给已卸载实例）与永不释放的隐藏根。
    ///
    /// 返回值是这条级联路径删掉的全部节点；`flush` 那条路径已经在
    /// `Invalidations.removed` 里报过同一批节点，因此忽略返回值。
    fn remove_owner_cascade(&mut self, dom: &mut Dom, id: WidgetId) -> Vec<Element> {
        // 同批 `removed` 里通常包含整棵子树的多个 owner；上层先处理过它之后，
        // 后面的 id 已不在表里，直接跳过（避免对同一棵大树反复做 O(n) 展开）。
        if !self.widgets.contains(id) {
            return Vec::new();
        }
        let mut owners = self.subtree_ids(id);
        let mut removed = self.close_overlays_for(dom, &mut owners);
        for owner in owners {
            if let Some(root) = self.root_of(owner) {
                removed.extend(dom.remove_subtree(root).nodes);
            }
            self.remove_instance(owner);
        }
        self.roots.retain(|root_id| *root_id != id);
        removed
    }

    /// 清理已删除 DOM 节点对应的 WidgetTree 状态：关闭归属浮层、移除实例。
    ///
    /// 与 `remove_owner_cascade` 的区别：不再删除 DOM 子树（DOM 已在别处删除），
    /// 仅做浮层关闭与实例表清理。用于 `Runtime::reconcile_removed` 路径。
    pub(crate) fn cleanup_owners(&mut self, dom: &mut Dom, owners: &[WidgetId]) {
        if owners.is_empty() {
            return;
        }
        let mut all_owners: Vec<WidgetId> = owners.to_vec();
        // 关闭浮层并收集浮层内容里的其它实例
        self.close_overlays_for(dom, &mut all_owners);
        // 移除所有相关实例（含浮层内容里挂载的后代）
        for owner in &all_owners {
            self.remove_instance(*owner);
        }
        // 从根列表清理
        self.roots.retain(|root_id| !all_owners.contains(root_id));
    }

    /// 关闭归属于 `owners` 的浮层，并把浮层内容里的其它实例并入 `owners`。
    ///
    /// 嵌套浮层要迭代到不再发现新的 owner：关掉一层可能露出它内容里挂的另一层。
    /// 返回被关掉的浮层内容节点，供调用方统一上报结构删除。
    fn close_overlays_for(&mut self, dom: &mut Dom, owners: &mut Vec<WidgetId>) -> Vec<Element> {
        let mut closed: Vec<Element> = Vec::new();
        let mut removed = Vec::new();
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
                if let Some(dropped) = dom.close_overlay(root) {
                    removed.extend(dropped.nodes);
                    for owner in dropped.owners {
                        for descendant in self.subtree_ids(owner) {
                            if !owners.contains(&descendant) {
                                owners.push(descendant);
                            }
                        }
                    }
                }
            }
        }
        removed
    }

    /// 在指定实例上构造 `Ctx` 并执行一次派发，返回产物与全部副作用。
    ///
    /// **不 flush**：收口时机是这个流程里唯一带语义的部分（命令 / 事件 / 消息 /
    /// 布局后回调立即 flush，主题 sync 攒批，向上动作在 `flush` 内部执行且不能再 flush），
    /// 所以这里只做「构造 + 收集」，由调用方决定何时、以何种粒度收口。
    fn with_ctx<R>(
        &mut self,
        id: WidgetId,
        dom: &mut Dom,
        f: impl FnOnce(&mut dyn super::ctx::Widget, &mut Ctx<'_>) -> R,
    ) -> Option<(R, Effects)> {
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let channels = self.channels();
        // 实例可变借用与父边可变借用来自不同字段：派发期可以同时持有。
        let parents = &mut self.parents;
        let slot = self.widgets.get_mut(id)?;
        let root = slot.root;
        let mut effects = Effects::default();
        let value = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                root,
                parents,
                theme,
                EffectSink {
                    posted: &mut effects.posted,
                    timers: &mut effects.timers,
                    actions: &mut effects.actions,
                    channels,
                },
                MountSink {
                    mounts: &mut effects.mounts,
                    unmounts: &mut effects.unmounts,
                    removed: &mut effects.removed,
                    reserver,
                },
            );
            f(&mut *slot.widget, &mut cx)
        };
        Some((value, effects))
    }

    /// 收口一次派发：立即 flush，并把命令 / 定时器包成 `CommandOutcome`。
    fn finish(&mut self, dom: &mut Dom, effects: Effects, consumed: bool) -> CommandOutcome {
        let Effects {
            posted,
            timers,
            mounts,
            unmounts,
            removed,
            actions,
        } = effects;
        self.flush(dom, mounts, unmounts, removed, actions);
        CommandOutcome {
            consumed,
            commands: posted,
            timers,
        }
    }

    /// 处理一条命令。
    pub(crate) fn handle_command(
        &mut self,
        id: WidgetId,
        command: &RawCommand,
        dom: &mut Dom,
    ) -> Option<CommandOutcome> {
        let (consumed, effects) = self.with_ctx(id, dom, |widget, cx| widget.on_command(command, cx))?;
        Some(self.finish(dom, effects, consumed))
    }

    /// 把一条节点级事件交给指定实例。
    pub(crate) fn handle_event(&mut self, id: WidgetId, event: &UiEvent, dom: &mut Dom) -> Option<CommandOutcome> {
        let (flow, effects) = self.with_ctx(id, dom, |widget, cx| widget.on_event(event, cx))?;
        Some(self.finish(dom, effects, flow == EventFlow::Handled))
    }

    /// 把一条跨线程消息直落归属实例（不冒泡）。
    ///
    /// 返回 `None` 表示落点已卸载：消息按句柄失效契约静默丢弃。
    /// `msg` 以 `&mut dyn Any` 交给实例，接收方按类型认领。
    pub(crate) fn handle_message(&mut self, id: WidgetId, msg: &mut dyn Any, dom: &mut Dom) -> Option<CommandOutcome> {
        let (consumed, effects) = self.with_ctx(id, dom, |widget, cx| widget.on_message(msg, cx))?;
        Some(self.finish(dom, effects, consumed))
    }

    /// 执行一个实例的布局后回调（`relayout` 之后、渲染之前）。
    ///
    /// 返回 `None` 表示实例已卸载或本帧没有请求。
    pub(crate) fn handle_after_layout(&mut self, id: WidgetId, dom: &mut Dom) -> Option<CommandOutcome> {
        let ((), effects) = self.with_ctx(id, dom, |widget, cx| widget.after_layout(cx))?;
        Some(self.finish(dom, effects, false))
    }

    /// 推进所有实例的帧动画 / 轮询。
    pub(crate) fn tick(&mut self, dt: f64, dom: &mut Dom) -> Vec<(WidgetId, CommandOutcome)> {
        let ids: Vec<WidgetId> = self.widgets.keys().collect();
        let mut out = Vec::new();
        for id in ids {
            let Some(((), effects)) = self.with_ctx(id, dom, |widget, cx| widget.tick(dt, cx)) else {
                continue;
            };
            let Effects {
                posted,
                timers,
                mounts,
                unmounts,
                removed,
                actions,
            } = effects;
            self.flush(dom, mounts, unmounts, removed, actions);
            if !posted.is_empty() || !timers.is_empty() {
                out.push((
                    id,
                    CommandOutcome {
                        consumed: false,
                        commands: posted,
                        timers,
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
