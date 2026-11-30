//! 实例树：跨帧存活的 Widget、它们的父子关系、根节点与主题。
//!
//! 顶层实例挂在 `roots`；内嵌实例由 `Ctx::mount` 发号，批末由 [`WidgetTree::flush`]
//! 写入 `parent/children`。DOM 结构仍只有 `Dom` 一个真源，这里只记录 Widget 实例关系。

use crate::dom::{Dom, Element, EventFlow, RawCommand, UiEvent, WidgetId};
use std::any::Any;
use std::rc::Rc;

use super::arena::{Arena, Reserver};
use super::ctx::{Ctx, EffectSink, MountSink};
use super::theme::UiTheme;

/// 一次定时请求。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimerRequest {
    /// 距现在的秒数；负数按 0 处理。
    pub delay: f64,
    /// 请求方自定义标签，用来区分同一 Widget 的多个定时行为。
    pub tag: u64,
}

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
    /// 是否消费。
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
    /// 逻辑父实例（`None` = 顶层）。
    ///
    /// 子实例列表**不在这里存**：DOM 的 `owner` + 父子关系已经是唯一真源，
    /// 再维护一份 `children` 就是第二个可能失同步的结构（曾经就是这样）。
    /// 需要遍历子实例时按 DOM 先序收集归属者（见 [`owned_widgets`]）。
    parent: Option<WidgetId>,
}

/// 收集 `root` 子树里归属**其它实例**的 Widget（DOM 先序、按实例去重）。
///
/// 实例表不存子列表的代价就在这里：遍历一次 DOM，换来结构只有一个真源。
/// 复杂度 O(子树节点数)，只在主题切换与卸载时发生。
fn owned_widgets(dom: &Dom, root: Element, exclude: Option<WidgetId>) -> Vec<WidgetId> {
    let mut out: Vec<WidgetId> = Vec::new();
    let mut stack = vec![root];
    while let Some(current) = stack.pop() {
        if let Some(node) = dom.get(current) {
            if let Some(owner) = node.owner()
                && exclude != Some(owner)
                && !out.contains(&owner)
            {
                out.push(owner);
            }
            stack.extend(node.child_nodes().iter().rev().copied());
        }
    }
    out
}

/// 结构事实树：跨帧存活的 Widget 实例、根节点与主题。
///
/// 结构（父子、顺序、归属）的唯一真源是 `Dom`；这里只保留「实例 → 根节点」这一条
/// 实例身份事实，以及实例自身持有的 Widget 对象。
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
                parent: None,
            },
        );
        debug_assert!(placed, "预留 id 必须仍有效");
        self.roots.push(id);
    }

    /// 批末提交挂载 / 卸载：此时当前 Widget 不再被实例表借出。
    ///
    /// `removed` 是「结构删除波及的其它实例」：它们的 DOM 已经不存在，实例表里
    /// 不能再留着悬挂的根节点。先清实例，再装新实例，最后才是卸载子树。
    pub(crate) fn flush(
        &mut self,
        dom: &mut Dom,
        mounts: Vec<PendingMount>,
        unmounts: Vec<PendingUnmount>,
        removed: Vec<WidgetId>,
    ) {
        for owner in removed {
            self.widgets.remove(owner);
            self.roots.retain(|root_id| *root_id != owner);
        }
        for request in unmounts {
            self.unmount_recursive(dom, request.id, request.root);
        }
        for mount in mounts {
            // 同批里先 mount 后 remove 父子树的场景：DOM 根已经被删，实例不能再入表，
            // 否则会留下一个永远收 tick/命令但没有任何节点的悬挂 Widget。
            if !dom.contains(mount.root) {
                continue;
            }
            self.widgets.insert_reserved(
                mount.id,
                WidgetSlot {
                    widget: mount.widget,
                    root: mount.root,
                    parent: Some(mount.parent_widget),
                },
            );
        }
    }

    /// 主题变化：按 DOM 先序（父先子）让每个实例幂等重写自己的节点。
    pub(crate) fn sync_widgets(&mut self, dom: &mut Dom, theme: &Rc<UiTheme>) -> Vec<(WidgetId, CommandOutcome)> {
        // 实例顺序来自 DOM：一个顶层实例覆盖它的整棵子树，子树里归属别的实例的节点
        // 按先序跟随其后。同一实例在多个节点上出现时只 `sync` 一次。
        let mut order: Vec<WidgetId> = Vec::new();
        for id in self.roots.clone() {
            order.push(id);
            if let Some(root) = self.root_of(id) {
                for owner in owned_widgets(dom, root, Some(id)) {
                    if !order.contains(&owner) {
                        order.push(owner);
                    }
                }
            }
        }
        let mut out = Vec::new();
        for id in order {
            self.sync_one(id, dom, theme, &mut out);
        }
        out
    }

    fn sync_one(
        &mut self,
        id: WidgetId,
        dom: &mut Dom,
        theme: &Rc<UiTheme>,
        out: &mut Vec<(WidgetId, CommandOutcome)>,
    ) {
        let reserver = self.widgets.reserver();
        let parent = self.widgets.get(id).and_then(|slot| slot.parent);
        let Some(slot) = self.widgets.get_mut(id) else {
            return;
        };
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                Rc::clone(theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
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
        let timer_requests: Vec<TimerRequest> = timers
            .into_iter()
            .map(|(delay, tag)| TimerRequest { delay, tag })
            .collect();
        self.flush(dom, mounts, unmounts, removed);
        if !posted.is_empty() || !timer_requests.is_empty() {
            out.push((
                id,
                CommandOutcome {
                    consumed: false,
                    commands: posted,
                    timers: timer_requests,
                    mounts: Vec::new(),
                    unmounts: Vec::new(),
                },
            ));
        }
    }

    /// 卸载一个实例：DOM 是结构的唯一真源，子树里归属其它实例的节点一并移除。
    ///
    /// 顺序是先摘实例、再删 DOM 子树：`remove_subtree` 要按旧几何登记损伤，
    /// 而实例表里已没有能继续写入这些节点的对象。
    pub(crate) fn unmount_recursive(&mut self, dom: &mut Dom, id: WidgetId, root: Element) {
        let mut owners = owned_widgets(dom, root, Some(id));
        owners.push(id);
        // 浮层是独立根，不在主树子树里：按归属把它们一并摘掉，否则残留浮层会
        // 继续绘制/命中；模态遮罩更是会让主树永久收不到指针事件。
        let overlay_roots: Vec<Element> = dom
            .overlays()
            .iter()
            .filter(|entry| dom.owner_of(entry.root).is_some_and(|owner| owners.contains(&owner)))
            .map(|entry| entry.root)
            .collect();
        for overlay_root in overlay_roots {
            for owner in owned_widgets(dom, overlay_root, None) {
                if !owners.contains(&owner) {
                    owners.push(owner);
                }
            }
            if let Some(removed) = dom.close_overlay(overlay_root) {
                for owner in removed.owners {
                    if !owners.contains(&owner) {
                        owners.push(owner);
                    }
                }
            }
        }
        for owner in owners {
            self.widgets.remove(owner);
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
        let parent = self.widgets.get(id).and_then(|slot| slot.parent);
        let slot = self.widgets.get_mut(id)?;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let consumed = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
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
        self.flush(dom, mounts, unmounts, removed);
        Some(CommandOutcome {
            consumed,
            commands: posted,
            timers: timers
                .into_iter()
                .map(|(delay, tag)| TimerRequest { delay, tag })
                .collect(),
            mounts: Vec::new(),
            unmounts: Vec::new(),
        })
    }

    /// 把一条节点级事件交给指定实例。
    pub(crate) fn handle_event(&mut self, id: WidgetId, event: &UiEvent, dom: &mut Dom) -> Option<CommandOutcome> {
        let theme = Rc::clone(&self.theme);
        let reserver = self.widgets.reserver();
        let parent = self.widgets.get(id).and_then(|slot| slot.parent);
        let slot = self.widgets.get_mut(id)?;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let flow = {
            let mut cx = Ctx::new(
                dom,
                id,
                parent,
                Rc::clone(&theme),
                EffectSink {
                    posted: &mut posted,
                    timers: &mut timers,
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
        self.flush(dom, mounts, unmounts, removed);
        Some(CommandOutcome {
            consumed: flow == EventFlow::Handled,
            commands: posted,
            timers: timers
                .into_iter()
                .map(|(delay, tag)| TimerRequest { delay, tag })
                .collect(),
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
            let parent = self.widgets.get(id).and_then(|slot| slot.parent);
            let Some(slot) = self.widgets.get_mut(id) else {
                continue;
            };
            let mut posted = Vec::new();
            let mut timers = Vec::new();
            let mut mounts = Vec::new();
            let mut unmounts = Vec::new();
            let mut removed = Vec::new();
            {
                let mut cx = Ctx::new(
                    dom,
                    id,
                    parent,
                    Rc::clone(&theme),
                    EffectSink {
                        posted: &mut posted,
                        timers: &mut timers,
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
            let timer_requests: Vec<TimerRequest> = timers
                .into_iter()
                .map(|(delay, tag)| TimerRequest { delay, tag })
                .collect();
            self.flush(dom, mounts, unmounts, removed);
            if !posted.is_empty() || !timer_requests.is_empty() {
                out.push((
                    id,
                    CommandOutcome {
                        consumed: false,
                        commands: posted,
                        timers: timer_requests,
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
            current = self.widgets.get(id).and_then(|slot| slot.parent);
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
