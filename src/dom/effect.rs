//! 原语行为的输出：纯值效果，由 Runtime 翻译成损伤、脏边界、命令与调度。

use crate::geom::Rect;

use super::event::RawCommand;

/// 下一次唤醒时刻。`In` 必须是**精确剩余秒数**，不能用 bool 替代：
/// 光标闪烁靠 `WaitUntil` 到点唤醒，轮询会把它变成 60fps 空转。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wake {
    /// 不需要下一帧。
    Never,
    /// 满帧推进（动画 / 惯性）。
    Now,
    /// 到期秒数（光标 / 延时）。
    In(f64),
}

impl Wake {
    /// 合并两个唤醒请求，取最早者。
    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        if matches!(self, Self::Now) || matches!(other, Self::Now) || !self.finite() || !other.finite() {
            return Self::Now;
        }
        match (self, other) {
            (Self::Never, value) => value,
            (value, Self::Never) => value,
            (Self::In(a), Self::In(b)) => Self::In(a.min(b)),
            (Self::Now, _) | (_, Self::Now) => Self::Now,
        }
    }

    /// 延时值是否有限；非有限值统一按满帧推进，避免 `WaitUntil` 收到 NaN。
    fn finite(self) -> bool {
        match self {
            Self::In(seconds) => seconds.is_finite(),
            _ => true,
        }
    }

    /// 汇总一组唤醒请求。空集合表示静止帧。
    pub fn fold(values: impl IntoIterator<Item = Self>) -> Self {
        values.into_iter().fold(Self::Never, Self::merge)
    }

    /// 转成 `frame_delay()` 的口径：静止为 `None`。
    #[must_use]
    pub fn as_frame_delay(self) -> Option<f64> {
        match self {
            Self::Never => None,
            Self::Now => Some(0.0),
            Self::In(seconds) if seconds.is_finite() => Some(seconds.max(0.0)),
            Self::In(_) => Some(0.0),
        }
    }
}

/// 原语 `on_event` / `tick` 的产出。
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// 需要重画的逻辑矩形（由 Runtime 转物理像素并入单矩形损伤）。
    Repaint(Rect),
    /// 需要重排。
    Relayout,
    /// 上报业务命令。
    Command(RawCommand),
    /// 写入系统剪贴板（拷贝 / 剪切）。
    ///
    /// 原语只产纯值：真正写宿主由 Runtime 在帧边界做，`dom` 不碰平台层。
    Clipboard(String),
    /// 请求下一次 tick。
    Wake(Wake),
    /// 本原语**不认领**这个事件，Runtime 应继续沿父链派发。
    ///
    /// 由处理事件的一方直接声明，而不是让 Runtime 从"效果为空"之类的间接信号推断。
    /// 典型用途：滚动容器已到边界，把滚轮让给祖先容器接力（嵌套滚动）。
    Unhandled,
}

impl Effect {
    /// 提取调度信息，供 Runtime 汇总。
    #[must_use]
    pub fn wake(&self) -> Wake {
        match self {
            Self::Wake(wake) => *wake,
            _ => Wake::Never,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_takes_the_earliest_wake() {
        assert_eq!(Wake::Never.merge(Wake::Never), Wake::Never);
        assert_eq!(Wake::Never.merge(Wake::In(0.3)), Wake::In(0.3));
        assert_eq!(Wake::In(0.9).merge(Wake::In(0.3)), Wake::In(0.3));
        assert_eq!(Wake::In(0.3).merge(Wake::Now), Wake::Now);
        assert_eq!(Wake::Now.merge(Wake::Never), Wake::Now);
    }

    #[test]
    fn non_finite_delay_degrades_to_full_frame() {
        assert_eq!(Wake::In(f64::NAN).merge(Wake::Never), Wake::Now);
        assert_eq!(Wake::In(f64::NAN).merge(Wake::In(0.3)), Wake::Now);
        assert_eq!(Wake::In(f64::NAN).as_frame_delay(), Some(0.0));
    }

    #[test]
    fn fold_of_empty_set_is_idle() {
        assert_eq!(Wake::fold([]), Wake::Never);
        assert_eq!(Wake::as_frame_delay(Wake::Never), None);
        assert_eq!(Wake::fold([Wake::In(0.53), Wake::In(0.2)]), Wake::In(0.2));
    }

    #[test]
    fn frame_delay_keeps_exact_remaining_seconds() {
        assert_eq!(Wake::In(0.53).as_frame_delay(), Some(0.53));
        assert_eq!(Wake::Now.as_frame_delay(), Some(0.0));
        assert_eq!(Wake::In(-1.0).as_frame_delay(), Some(0.0));
    }

    #[test]
    fn only_wake_effects_request_a_frame() {
        let rect = crate::geom::rect(0.0, 0.0, 10.0, 10.0);
        assert_eq!(Effect::Repaint(rect).wake(), Wake::Never);
        assert_eq!(Effect::Relayout.wake(), Wake::Never);
        assert_eq!(Effect::Clipboard("hi".to_owned()).wake(), Wake::Never);
        assert_eq!(Effect::Wake(Wake::In(0.5)).wake(), Wake::In(0.5));
    }
}
