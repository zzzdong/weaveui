//! 组件面：**用户唯一需要实现的契约**。
//!
//! `Component` 是 `Widget` 的用户面视图：同样是"build 一次 + 直写 DOM"，但参数与
//! 返回值都是 [`Element`]（不透明句柄），业务代码不会出现 `NodeId`、`Dom` 或节点表。
//!
//! 运行时只认 [`Widget`]：框架用 [`ComponentAdapter`] 把每个 `Component` 包成一个
//! `Widget`。因此全库仍然只有**一套生命周期、一棵树**，不存在两条并行的驱动路径。
//!
//! 写自定义控件（自绘图表、终端画布）时才需要 `Ctx::create` / `set_data` 这组原语
//! 写面；普通业务组件只组合内置控件即可。

use crate::dom::{DragPayload, Element, EventFlow, RawCommand, UiEvent};

use super::ctx::{Ctx, Widget};

/// 一个业务组件：结构只建一次，之后在事件 / 命令 / tick 里改自己的节点。
pub trait Component: std::any::Any + 'static {
    /// 只调用一次：建立自己的 DOM 子树并返回根节点句柄。
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;

    /// 节点级输入事件：沿 DOM 祖先链投递，返回是否处理。
    fn on(&mut self, _event: &UiEvent, _cx: &mut Ctx<'_>) -> EventFlow {
        EventFlow::Pass
    }

    /// 幂等重写：主题 / 外部因素变化时把当前值重新写一遍。
    fn sync(&mut self, _cx: &mut Ctx<'_>) {}

    /// 处理语义命令；返回是否消费。
    fn command(&mut self, _cmd: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        false
    }

    /// 每帧推进（动画 / 轮询）。
    fn tick(&mut self, _dt: f64, _cx: &mut Ctx<'_>) {}

    /// 处理直接子控件上报的类型化动作；返回是否消费。
    fn on_child_action(
        &mut self,
        _from: crate::dom::WidgetId,
        _action: &mut dyn std::any::Any,
        _cx: &mut Ctx<'_>,
    ) -> bool {
        false
    }

    /// 这个节点能否作为拖动源；返回负载即可拖。
    fn drag_payload(&self, _el: Element) -> Option<DragPayload> {
        None
    }

    /// 这个节点能否接住该负载（拖放目标按命中节点判定）。
    fn accepts_drop(&self, _el: Element, _payload: &DragPayload) -> bool {
        false
    }
}

/// 把组件适配成运行时契约；这是**唯一**实现 [`Widget`] 的公开入口。
pub(crate) struct ComponentAdapter<T> {
    component: T,
}

impl<T: Component> ComponentAdapter<T> {
    pub(crate) fn new(component: T) -> Self {
        Self { component }
    }

    /// 取回组件本体（宿主用 `Runtime::component_mut` 改业务状态）。
    pub(crate) fn component_mut(&mut self) -> &mut T {
        &mut self.component
    }
}

impl<T: Component> Widget for ComponentAdapter<T> {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.component.build(cx)
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        self.component.on(event, cx)
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.component.sync(cx);
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        self.component.command(command, cx)
    }

    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>) {
        self.component.tick(dt, cx);
    }

    fn on_child_action(
        &mut self,
        from: crate::dom::WidgetId,
        action: &mut dyn std::any::Any,
        cx: &mut Ctx<'_>,
    ) -> bool {
        self.component.on_child_action(from, action, cx)
    }

    fn drag_payload_at(&self, node: Element) -> Option<DragPayload> {
        self.component.drag_payload(node)
    }

    fn accepts_drop_at(&self, node: Element, payload: &DragPayload) -> bool {
        self.component.accepts_drop(node, payload)
    }
}
