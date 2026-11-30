//! 滚动原语：滚轮即时滚动 + 指数衰减惯性。
//!
//! 速度放在 `ScrollState`（实体跨帧保留），不会被每帧声明重建清零；
//! `tick` 返回 `Wake::Now` 请求满帧推进，撞到两端或速度低于阈值时停下。
//!
//! 偏移变化一律同时产出 [`Effect::Relayout`]：内容位置由布局层按偏移写回
//! （见 `layout::engine::write_back`），只重画不重排会让内容原地不动。

use crate::dom::scrollbar::{ScrollbarMetrics, metrics};
use crate::dom::{Effect, RawCommand, RawEventKind, ScrollAxis, ScrollDrag, ScrollState, Wake};

use super::{PrimitiveCtx, repaint};

/// 每个滚轮像素换算成多少 px/s 的冲量。
const IMPULSE: f64 = 10.0;
/// 指数衰减系数（1/s）。
const DECAY: f64 = 6.0;
/// 低于这个速度就停。
const MIN_SPEED: f64 = 20.0;
/// 速度上限。
const MAX_SPEED: f64 = 2400.0;
/// 超过这个帧间隔认为窗口挂起过，直接停，别在恢复时补滑一大段。
const MAX_FRAME_SECONDS: f64 = 0.2;

fn max_offset(ctx: &PrimitiveCtx<'_>) -> f64 {
    ctx.env.scroll_extent().map_or(f64::INFINITY, |(_, max)| max.max(0.0))
}

/// 偏移变化后通知拥有者 Widget：虚拟列表按 `offset` 裁剪可见行。
fn report_offset(ctx: &PrimitiveCtx<'_>, delta: f64, offset: f64) -> Option<Effect> {
    let target = ctx.widget?;
    Some(Effect::Command(RawCommand::Scroll { target, delta, offset }))
}

pub(super) fn on_event(ctx: &PrimitiveCtx<'_>, scroll: &mut ScrollState, event: &RawEventKind) -> Vec<Effect> {
    match event {
        RawEventKind::Wheel { delta_x, delta_y } => {
            // 只吃自己轴向的增量；另一轴让祖先容器接力（横竖嵌套滚动）。
            let delta = match ctx.data.scroll().map(|(axis, _)| axis) {
                Some(ScrollAxis::Horizontal) => *delta_x,
                _ => *delta_y,
            };
            if !delta.is_finite() || delta == 0.0 {
                return vec![Effect::Unhandled];
            }
            let max = max_offset(ctx);
            let before = scroll.offset;
            scroll.offset = (scroll.offset + delta).clamp(0.0, max);

            let impulse = (delta * IMPULSE).clamp(-MAX_SPEED, MAX_SPEED);
            scroll.velocity = if scroll.velocity * impulse > 0.0 {
                (scroll.velocity + impulse).clamp(-MAX_SPEED, MAX_SPEED)
            } else {
                impulse
            };
            if scroll.velocity.abs() < MIN_SPEED {
                scroll.velocity = 0.0;
            }
            // 到边界且这一下推不动：显式让祖先容器接力，而不是让 Runtime 猜。
            if scroll.offset == before {
                scroll.velocity = 0.0;
                return vec![Effect::Unhandled];
            }

            let mut effects = vec![repaint(ctx), Effect::Relayout];
            if let Some(effect) = report_offset(ctx, scroll.offset - before, scroll.offset) {
                effects.push(effect);
            }
            if scroll.velocity != 0.0 {
                effects.push(Effect::Wake(Wake::Now));
            }
            effects
        }
        RawEventKind::PointerDown { x, y } => {
            // 手一按下就收住惯性，否则会出现「抓住页面还在滑」。
            scroll.velocity = 0.0;
            scroll.dragging = None;
            let Some(bar) = bar_metrics(ctx, scroll) else {
                return Vec::new();
            };
            let point = ctx.local(*x, *y);
            if !bar.contains(point) {
                return Vec::new();
            }
            // 点轨道即跳转，并从落点继续拖（与原生滚动条一致）。
            let target = bar.offset_at(point);
            let before = scroll.offset;
            scroll.offset = target;
            scroll.dragging = Some(ScrollDrag {
                grab: bar.axis_coord(point),
                start_offset: target,
            });
            let mut effects = vec![repaint(ctx), Effect::Relayout];
            if let Some(effect) = report_offset(ctx, scroll.offset - before, scroll.offset) {
                effects.push(effect);
            }
            effects
        }
        RawEventKind::PointerMove { x, y } => {
            // 拖拽期间 Runtime 会把移动事件捕获到这里；松手后靠这里自愈。
            if !ctx.env.is_dragging() {
                scroll.dragging = None;
                return Vec::new();
            }
            let Some(drag) = scroll.dragging else {
                return Vec::new();
            };
            let Some(bar) = bar_metrics(ctx, scroll) else {
                return Vec::new();
            };
            let next = bar
                .offset_dragged(ctx.local(*x, *y), drag.grab, drag.start_offset)
                .clamp(0.0, bar.max_offset);
            if next == scroll.offset {
                return Vec::new();
            }
            let before = scroll.offset;
            scroll.offset = next;
            let mut effects = vec![repaint(ctx), Effect::Relayout];
            if let Some(effect) = report_offset(ctx, scroll.offset - before, scroll.offset) {
                effects.push(effect);
            }
            effects
        }
        RawEventKind::PointerUp { .. } => {
            scroll.dragging = None;
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// 当前声明的滚动条几何（与绘制、命中同源）。
fn bar_metrics(ctx: &PrimitiveCtx<'_>, scroll: &ScrollState) -> Option<ScrollbarMetrics> {
    let (axis, scrollbar) = ctx.data.scroll()?;
    metrics(
        ctx.layout.bounds(),
        ctx.layout.content_size,
        scroll.offset,
        axis,
        scrollbar,
    )
}

pub(super) fn tick(ctx: &PrimitiveCtx<'_>, scroll: &mut ScrollState, dt: f64) -> Vec<Effect> {
    if !dt.is_finite() || dt <= 0.0 || dt > MAX_FRAME_SECONDS {
        scroll.velocity = 0.0;
        return Vec::new();
    }
    if scroll.velocity == 0.0 {
        return Vec::new();
    }

    let velocity = scroll.velocity * (-DECAY * dt).exp();
    if velocity.abs() < MIN_SPEED {
        scroll.velocity = 0.0;
        return Vec::new();
    }
    let delta = velocity * dt;
    let max = max_offset(ctx);
    let before = scroll.offset;
    scroll.offset = (scroll.offset + delta).clamp(0.0, max);
    let mut effects = vec![repaint(ctx), Effect::Relayout];
    if let Some(effect) = report_offset(ctx, scroll.offset - before, scroll.offset) {
        effects.push(effect);
    }
    let hit_edge = (delta > 0.0 && scroll.offset >= max) || (delta < 0.0 && scroll.offset <= 0.0);
    if hit_edge {
        scroll.velocity = 0.0;
        return effects;
    }

    scroll.velocity = velocity;
    effects.push(Effect::Wake(Wake::Now));
    effects
}
