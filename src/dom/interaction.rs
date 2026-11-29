//! 命中相关的小枚举：是否参与命中测试、指针形状。
//!
//! 视觉状态由 Widget 响应节点事件后显式写入 `Style`，DOM 不再维护交互状态机。

/// 是否参与命中测试。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PointerEvents {
    /// 正常参与。
    #[default]
    Auto,
    /// 穿透：不参与命中测试，事件落到其下的节点。
    None,
}

/// 鼠标指针形状。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Cursor {
    /// 系统默认。
    #[default]
    Default,
    /// 可点击（手指）。
    Pointer,
    /// 文本选区（I 形）。
    Text,
    /// 可拖动。
    Move,
    /// 禁止操作。
    NotAllowed,
    /// 水平调整大小。
    ResizeHorizontal,
    /// 垂直调整大小。
    ResizeVertical,
    /// 可抓取。
    Grab,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_neutral_variants() {
        assert_eq!(PointerEvents::default(), PointerEvents::Auto);
        assert_eq!(Cursor::default(), Cursor::Default);
    }

    #[test]
    fn pointer_events_none_is_distinguishable() {
        assert_ne!(PointerEvents::None, PointerEvents::default());
    }
}
