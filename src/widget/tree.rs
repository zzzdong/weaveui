//! 逻辑实例树：跨帧存活的 Widget、逻辑父子、根节点与主题。
//!
//! 顶层实例挂在 `roots`；内嵌实例由 `Ctx::mount` 发号，批末由 [`WidgetTree::flush`]
//! 写入 `children`。逻辑父子只在这里维护；视觉父子、样式与几何仍归 `Dom`。

use crate::dom::{Dom, Element, EventFlow, RawCommand, UiEvent, WidgetId};
use std::any::Any;
use std::rc::Rc;

use super::arena::{Arena, Reserver};
use super::ctx::{Ctx, EffectSink, MountSink};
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

/// 一条待应用的控制消息。
pub struct PendingTell {
    /// 发出方实例。
    pub from: WidgetId,
    /// 目标实例，必须是发出方的直接逻辑子。
    pub target: WidgetId,
    /// 类型擦除后的消息体；由目标控件的 `apply_msg` 解释。
    pub msg: Box<dyn Any>,
}

impl std::fmt::Debug for PendingTell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingTell")
            .field("from", &self.from)
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

/// 单轮 flush 允许应用的控制消息轮数，防止 `tell` 自激。
const MAX_TELL_ROUNDS: usize = 8;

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
    /// 逻辑子实例，顺序即挂载顺序。
    ///
    /// 这是逻辑父子的**唯一真源**：不存 `parent`，需要向上时反查。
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
        }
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
        tells: Vec<PendingTell>,
        actions: Vec<PendingAction>,
    ) {
        let mut mounts = mounts;
        let mut unmounts = unmounts;
        let mut removed = removed;
        let mut tells = tells;
        let mut actions = actions;
        for _ in 0..MAX_TELL_ROUNDS {
            for owner in std::mem::take(&mut removed) {
                self.remove_instance(owner);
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
                        children: Vec::new(),
                    },
                );
                if placed && let Some(parent) = self.widgets.get_mut(mount.parent_widget) {
                    parent.children.push(mount.id);
                }
            }
            if tells.is_empty() && actions.is_empty() {
                return;
            }
            for tell in std::mem::take(&mut tells) {
                self.apply_tell(
                    dom,
                    tell,
                    &mut mounts,
                    &mut unmounts,
                    &mut removed,
                    &mut tells,
                    &mut actions,
                );
            }
            for action in std::mem::take(&mut actions) {
                self.apply_action(
                    dom,
                    action,
                    &mut mounts,
                    &mut unmounts,
                    &mut removed,
                    &mut tells,
                    &mut actions,
                );
            }
        }
        debug_assert!(
            tells.is_empty() && actions.is_empty(),
            "控制消息或向上动作轮数超过上限，可能存在自激"
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_tell(
        &mut self,
        dom: &mut Dom,
        mut tell: PendingTell,
        mounts: &mut Vec<PendingMount>,
        unmounts: &mut Vec<PendingUnmount>,
        removed: &mut Vec<WidgetId>,
        tells: &mut Vec<PendingTell>,
        actions: &mut Vec<PendingAction>,
    ) {
        if !self.widgets.contains(tell.target) {
            return;
        }
        let parent = self.parent_of(tell.target);
        debug_assert_eq!(parent, Some(tell.from), "控制消息只能发给直接逻辑子实例");
        if parent != Some(tell.from) {
            return;
        }
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let scope = self.subtree_ids(tell.target);
        let Some(slot) = self.widgets.get_mut(tell.target) else {
            return;
        };
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut new_mounts = Vec::new();
        let mut new_unmounts = Vec::new();
        let mut new_removed = Vec::new();
        let mut new_tells = Vec::new();
        let mut new_actions = Vec::new();
        let applied = {
            let mut cx = Ctx::new(
                dom,
                tell.target,
                parent,
                scope,
                theme,
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    tells: &mut new_tells,
                    actions: &mut new_actions,
                },
                MountSink {
                    mounts: &mut new_mounts,
                    unmounts: &mut new_unmounts,
                    removed: &mut new_removed,
                    reserver,
                },
            );
            slot.widget.apply_msg(&mut *tell.msg, &mut cx)
        };
        debug_assert!(applied, "控制消息类型与目标控件不匹配");
        mounts.extend(new_mounts);
        unmounts.extend(new_unmounts);
        removed.extend(new_removed);
        tells.extend(new_tells);
        actions.extend(new_actions);
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_action(
        &mut self,
        dom: &mut Dom,
        mut action: PendingAction,
        mounts: &mut Vec<PendingMount>,
        unmounts: &mut Vec<PendingUnmount>,
        removed: &mut Vec<WidgetId>,
        tells: &mut Vec<PendingTell>,
        actions: &mut Vec<PendingAction>,
    ) {
        let Some(parent) = self.parent_of(action.from) else {
            return;
        };
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let scope = self.subtree_ids(parent);
        let grandparent = self.parent_of(parent);
        let Some(slot) = self.widgets.get_mut(parent) else {
            return;
        };
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut new_mounts = Vec::new();
        let mut new_unmounts = Vec::new();
        let mut new_removed = Vec::new();
        let mut new_tells = Vec::new();
        let mut new_actions = Vec::new();
        let mut cx = Ctx::new(
            dom,
            parent,
            grandparent,
            scope,
            theme,
            EffectSink {
                posted: &mut posted,
                timers: &mut timers,
                tells: &mut new_tells,
                actions: &mut new_actions,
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
        tells.extend(new_tells);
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
        let mut tells = Vec::new();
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
                &mut tells,
                &mut actions,
            );
        }
        // 两阶段：所有控件先写基线，再统一应用宿主 / XML 的属性消息。
        self.flush(dom, mounts, unmounts, removed, tells, actions);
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
        all_tells: &mut Vec<PendingTell>,
        all_actions: &mut Vec<PendingAction>,
    ) {
        let reserver = self.widgets.reserver();
        let parent = self.parent_of(id);
        let scope = self.subtree_ids(id);
        let Some(slot) = self.widgets.get_mut(id) else {
            return;
        };
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut tells = Vec::new();
        let mut actions = Vec::new();
        {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                scope,
                Rc::clone(theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    tells: &mut tells,
                    actions: &mut actions,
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
        all_tells.extend(tells);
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
    #[must_use]
    pub(crate) fn parent_of(&self, id: WidgetId) -> Option<WidgetId> {
        self.widgets
            .iter()
            .find_map(|(owner, slot)| (owner != id && slot.children.contains(&id)).then_some(owner))
    }

    fn collect_logical_order(&self, id: WidgetId, out: &mut Vec<WidgetId>) {
        if out.contains(&id) {
            return;
        }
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
        if let Some(parent) = self.parent_of(id)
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
        let mut owners = self.subtree_ids(id);
        let mut closed = Vec::new();
        // 浮层是独立根，不在主树子树里：按归属把它们一并摘掉，否则残留浮层会
        // 继续绘制/命中；嵌套浮层要迭代到不再发现新的 owner。
        loop {
            let overlay_roots: Vec<Element> = dom
                .overlays()
                .iter()
                .filter(|entry| !closed.contains(&entry.root))
                .filter(|entry| dom.owner_of(entry.root).is_some_and(|owner| owners.contains(&owner)))
                .map(|entry| entry.root)
                .collect();
            if overlay_roots.is_empty() {
                break;
            }
            for overlay_root in overlay_roots {
                closed.push(overlay_root);
                if let Some(removed) = dom.close_overlay(overlay_root) {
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
        for owner in owners {
            self.remove_instance(owner);
        }
        dom.remove_subtree(root);
        self.roots.retain(|root_id| *root_id != id);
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
        let scope = self.subtree_ids(id);
        let slot = self.widgets.get_mut(id)?;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut tells = Vec::new();
        let mut actions = Vec::new();
        let consumed = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                scope,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    tells: &mut tells,
                    actions: &mut actions,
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
        self.flush(dom, mounts, unmounts, removed, tells, actions);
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
        let scope = self.subtree_ids(id);
        let slot = self.widgets.get_mut(id)?;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut tells = Vec::new();
        let mut actions = Vec::new();
        let flow = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                scope,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
                    tells: &mut tells,
                    actions: &mut actions,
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
        self.flush(dom, mounts, unmounts, removed, tells, actions);
        Some(CommandOutcome {
            consumed: flow == EventFlow::Handled,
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
            let scope = self.subtree_ids(id);
            let Some(slot) = self.widgets.get_mut(id) else {
                continue;
            };
            let mut posted = Vec::new();
            let mut timers = Vec::new();
            let mut mounts = Vec::new();
            let mut unmounts = Vec::new();
            let mut removed = Vec::new();
            let mut tells = Vec::new();
            let mut actions = Vec::new();
            {
                let mut cx = Ctx::new(
                    dom,
                    id,
                    parent,
                    scope,
                    Rc::clone(&theme),
                    EffectSink {
                        posted: &mut posted,
                        timers: &mut timers,
                        tells: &mut tells,
                        actions: &mut actions,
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
            self.flush(dom, mounts, unmounts, removed, tells, actions);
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
