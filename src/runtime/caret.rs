//! 插入符闪烁相位与帧调度。
//!
//! 相位留在渲染调度层而不是实体表（决策 R4）：写进实体会触发样式比较与整节点重画，
//! 而闪烁只需要一条细线大小的损伤。`frame_delay` 的纯函数也在这里，便于脱离窗口后端单测。

use crate::dom::Wake;

/// 闪烁周期（秒）：亮、灭各半周期。
pub(super) const CARET_PERIOD: f64 = 0.53;

#[derive(Debug, Clone, Copy)]
pub(super) struct CaretBlink {
    /// 距上一次翻转过了多久。
    pub(super) elapsed: f64,
    /// 当前是否处于“亮”相。
    pub(super) visible: bool,
}

impl Default for CaretBlink {
    fn default() -> Self {
        Self {
            elapsed: 0.0,
            visible: true,
        }
    }
}

impl CaretBlink {
    /// 任何输入都让光标立刻回到亮相并重新计时（打字时不该猜相位）。
    pub(super) fn reset(&mut self) {
        self.elapsed = 0.0;
        self.visible = true;
    }
}

/// 活跃 tick 的唤醒与插入符相位取更早的到期时刻。
///
/// `active` 但 `Never` 表示本帧刚激活、还没被 tick 推进过的实体：下一帧必须立刻排。
pub(super) fn next_frame_delay(active: bool, wake: Wake, caret: Option<f64>, timer: Option<f64>) -> Option<f64> {
    let tick = active.then(|| wake.as_frame_delay().unwrap_or(0.0));
    [tick, caret, timer]
        .into_iter()
        .flatten()
        .fold(None, |acc: Option<f64>, value| {
            Some(acc.map_or(value, |min| min.min(value)))
        })
}
