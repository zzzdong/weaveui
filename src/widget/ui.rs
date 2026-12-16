//! 运行时外壳：持有实例树与路由器，是宿主唯一的驱动入口。
//!
//! 所有 Widget 都是保留式的：挂载即建 DOM 子树，之后由实例自己在命令 / tick 里写入。

use crate::dom::{Dom, Element, RawCommand, UiEvent, WidgetId};

use super::component::{Component, ComponentAdapter};
use super::ctx::{self, EffectSink, MountSink, PendingEdit, Widget, WidgetHandle};
use super::router::{CommandRouter, RouteReport};
use super::theme::UiTheme;
use super::tree::{CommandOutcome, WidgetTree};

/// Widget 运行时：实例树 + 路由 + 定时器。
#[derive(Default)]
pub struct UiRuntime {
    // WidgetTree 里的 Box<dyn Widget> 不实现 Debug，这里手写最小实现。
    tree: WidgetTree,
    router: CommandRouter,
}

impl UiRuntime {
    /// 空运行时。
    #[must_use]
    pub fn new() -> Self {
        Self {
            tree: WidgetTree::new(),
            router: CommandRouter::new(),
        }
    }

    /// 当前主题（只读借用）。
    #[must_use]
    pub fn theme(&self) -> &UiTheme {
        self.tree.theme()
    }

    /// 取走本帧排队等待执行的编辑动作。
    pub(crate) fn take_edits(&mut self) -> Vec<PendingEdit> {
        self.tree.take_edits()
    }

    /// 取走本帧控件排队的写剪贴板文本。
    pub(crate) fn take_clipboard(&mut self) -> Vec<String> {
        self.tree.take_clipboard()
    }

    /// 切换主题（下一帧统一 `sync`）。
    pub fn set_theme(&mut self, theme: UiTheme) {
        self.tree.set_theme(theme);
    }

    /// 挂载一个组件：构建一次 DOM 子树，挂到主树根末尾。
    pub fn mount(&mut self, dom: &mut Dom, component: impl Component) -> WidgetHandle {
        self.mount_any(dom, ComponentAdapter::new(component))
    }

    /// 挂载任意运行时单元（框架内部）。
    pub(crate) fn mount_any(&mut self, dom: &mut Dom, widget: impl Widget) -> WidgetHandle {
        let theme = self.tree.theme_shared();
        let id = self.tree.alloc_widget();
        let reserver = self.tree.reserver();
        let channels = self.tree.channels();
        let parents = self.tree.parents_mut();
        let mut widget = widget;
        let mut posted = Vec::new();
        let mut timers = Vec::new();
        let mut mounts = Vec::new();
        let mut unmounts = Vec::new();
        let mut removed = Vec::new();
        let mut actions = Vec::new();
        let root = {
            let mut cx = ctx::Ctx::new(
                dom,
                id,
                None,
                Element::default(),
                parents,
                theme,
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
            widget.build(&mut cx)
        };
        dom.attach(dom.root(), root);
        self.tree.insert_widget(id, Box::new(widget), root);
        let mut commands = posted;
        for (_, outcome) in self.tree.flush(dom, mounts, unmounts, removed, actions) {
            commands.extend(outcome.commands);
            timers.extend(outcome.timers);
        }
        self.router.enqueue(commands);
        for timer in timers {
            self.router.wake_in(timer.target, timer.delay, timer.tag);
        }
        WidgetHandle { id, root }
    }

    /// 卸载一个组件：先递归删 DOM 子树（产生损伤），再移除实例。
    ///
    /// 返回被删掉的节点（`None` 表示实例不存在）。运行时用这批节点收尾焦点 /
    /// 悬停 / 捕获等「当前目标」指针，与 `Ctx::remove` 触发的结构删除走同一条路径。
    pub fn unmount(&mut self, dom: &mut Dom, id: WidgetId) -> Option<Vec<Element>> {
        let root = self.tree.root_of(id)?;
        Some(self.tree.unmount_recursive(dom, id, root))
    }

    /// 处理一批命令（含已到期的 Widget 定时器），返回路由统计。
    pub fn route(&mut self, dom: &mut Dom, commands: Vec<RawCommand>, now: f64) -> RouteReport {
        self.router.run(&mut self.tree, dom, commands, now)
    }

    /// 把节点级事件沿 DOM 祖先链投递给 Widget，返回是否被处理。
    ///
    /// 同一事件里每个 Widget 只收一次：父 Widget 拥有多个祖先节点时不会重复投递。
    pub fn route_event(&mut self, dom: &mut Dom, event: &UiEvent) -> bool {
        // 祖先链在 `Dom` 内部是 `Element`：句柄只在对外边界出现。
        let mut current = Some(event.target);
        let mut seen: Vec<WidgetId> = Vec::new();
        while let Some(node) = current {
            let Some(widget) = dom.owner_of(node) else {
                current = dom.parent_of(node);
                continue;
            };
            if !seen.contains(&widget) {
                seen.push(widget);
                if let Some(outcome) = self.tree.handle_event(widget, event, dom) {
                    self.router.enqueue(outcome.commands);
                    for timer in outcome.timers {
                        self.router.wake_in(timer.target, timer.delay, timer.tag);
                    }
                    if outcome.consumed {
                        return true;
                    }
                }
            }
            current = dom.parent_of(node);
        }
        false
    }

    /// 取出所有已到期的 Widget 定时器，转成命令走同一条派发链。
    #[must_use]
    pub fn take_due_timers(&mut self, now: f64) -> Vec<RawCommand> {
        self.router.take_due(now)
    }

    /// 取走全部待派发的跨线程消息（帧首调用一次）。
    #[must_use]
    pub(crate) fn take_messages(&mut self) -> Vec<(WidgetId, Box<dyn std::any::Any + Send>)> {
        self.tree.take_messages()
    }

    /// 把跨线程消息直落归属实例（不冒泡）；返回被认领的消息数。
    ///
    /// 实例已卸载的消息静默丢弃；派发期产出的命令 / 定时器进路由器，同一帧内
    /// 随命令一起处理。
    pub(crate) fn dispatch_messages(
        &mut self,
        dom: &mut Dom,
        messages: Vec<(WidgetId, Box<dyn std::any::Any + Send>)>,
    ) -> usize {
        let mut handled = 0;
        for (id, mut message) in messages {
            if !self.tree.contains(id) {
                continue;
            }
            if let Some(outcome) = self.tree.handle_message(id, message.as_mut(), dom) {
                if outcome.consumed {
                    handled += 1;
                }
                self.router.enqueue(outcome.commands);
                for timer in outcome.timers {
                    self.router.wake_in(timer.target, timer.delay, timer.tag);
                }
            }
        }
        handled
    }

    /// 执行本帧请求的布局后回调；返回实际执行的次数。
    pub(crate) fn dispatch_after_layout(&mut self, dom: &mut Dom) -> usize {
        let requests = self.tree.take_after_layout_requests();
        let mut ran = 0;
        for id in requests {
            if !self.tree.contains(id) {
                continue;
            }
            if let Some(outcome) = self.tree.handle_after_layout(id, dom) {
                ran += 1;
                self.router.enqueue(outcome.commands);
                for timer in outcome.timers {
                    self.router.wake_in(timer.target, timer.delay, timer.tag);
                }
            }
        }
        ran
    }

    /// 消费帧 tick 的产物（命令 / 定时器），返回新请求的补帧数。
    pub fn route_tick_outcomes(&mut self, outcomes: Vec<(WidgetId, CommandOutcome)>, now: f64) -> usize {
        self.router.apply_tick_outcomes(&mut self.tree, outcomes, now)
    }

    /// 最近一次 Widget 定时器到期时刻。
    #[must_use]
    pub fn next_timer_deadline(&self) -> Option<f64> {
        self.router.next_deadline()
    }

    /// 取走「主题已变」标记（Runtime 据此触发一次 `sync_widgets`）。
    pub fn take_theme_dirty(&mut self) -> bool {
        self.tree.take_theme_dirty()
    }

    /// 主题变化后让所有实例幂等重写自己的样式；返回的命令与定时器走正常路由。
    pub fn sync_widgets(&mut self, dom: &mut Dom) -> Vec<(WidgetId, CommandOutcome)> {
        self.tree.sync_widgets(dom)
    }

    /// 推进所有实例的 tick。
    pub(crate) fn tick(&mut self, dt: f64, dom: &mut Dom) -> Vec<(WidgetId, CommandOutcome)> {
        self.tree.tick(dt, dom)
    }
}

impl std::fmt::Debug for UiRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiRuntime").field("widgets", &self.tree.len()).finish()
    }
}

impl std::ops::Deref for UiRuntime {
    type Target = WidgetTree;

    fn deref(&self) -> &WidgetTree {
        &self.tree
    }
}

impl std::ops::DerefMut for UiRuntime {
    fn deref_mut(&mut self) -> &mut WidgetTree {
        &mut self.tree
    }
}
