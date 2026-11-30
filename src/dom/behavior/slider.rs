//! 滑块原语：点击轨道即跳转，按住后拖动连续改值。
//!
//! 值与输入框同款 **uncontrolled**：`SliderState` 是唯一真相，拖动时只重画本节点，
//! 不绕一圈"上报 → 重建声明 → 重排"。业务侧经 `RawCommand::SliderChanged` 按需订阅。
//! 坐标 ↔ 值的换算在 `node::slider`，与绘制共用一份公式。

use crate::dom::slider::value_from;
use crate::dom::{Effect, NodeData, RawCommand, RawEventKind, SliderState};

use super::{PrimitiveCtx, repaint};

pub(super) fn on_event(ctx: &PrimitiveCtx<'_>, slider: &mut SliderState, event: &RawEventKind) -> Vec<Effect> {
    match event {
        RawEventKind::PointerDown { x, .. } => apply(ctx, slider, ctx.local(*x, 0.0).x),
        // 按住后的移动由 Runtime 捕获到本实体；松手后 is_dragging 变假，拖动自然结束。
        RawEventKind::PointerMove { x, .. } if ctx.env.is_dragging() => apply(ctx, slider, ctx.local(*x, 0.0).x),
        _ => Vec::new(),
    }
}

fn apply(ctx: &PrimitiveCtx<'_>, slider: &mut SliderState, x: f64) -> Vec<Effect> {
    let NodeData::Slider(spec) = ctx.data else {
        return Vec::new();
    };
    let next = value_from(ctx.layout.bounds(), spec, x);
    if next == slider.value {
        return Vec::new();
    }
    slider.value = next;
    let mut effects = vec![repaint(ctx)];
    // 与输入框同款：没有归属 Widget 就不上报业务命令。
    if let Some(widget) = ctx.widget {
        effects.push(Effect::Command(RawCommand::SliderChanged {
            target: widget,
            key: ctx.id,
            value: next,
        }));
    }
    effects
}
