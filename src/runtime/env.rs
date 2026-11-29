//! 原语行为的环境快照。
//!
//! 这些值只在单帧派发期间有效：不与 `&mut Dom` 抢借用，也不缓存到实体里。
//! 从主循环搬出来的目的不是分层仪式，而是让“事件事实 → 环境快照”的转换集中在一处。

use std::sync::Arc;

use crate::dom::scrollbar::scrollable_extent;
use crate::dom::{Env, Node};

/// 原语行为可用的宿主能力快照。
pub(super) struct FrameEnv {
    pub(super) caret_hint: Option<usize>,
    pub(super) scroll_extent: Option<(f64, f64)>,
    pub(super) clipboard: Option<Arc<str>>,
    pub(super) dragging: bool,
    /// 窗口时钟（撤销合并窗口用）。
    pub(super) clock: f64,
    /// 本次按下的连击次数。
    pub(super) click_count: u8,
}

impl Env for FrameEnv {
    fn caret_offset(&self, _x: f64, _y: f64) -> Option<usize> {
        self.caret_hint
    }

    fn clipboard(&self) -> Option<Arc<str>> {
        self.clipboard.clone()
    }

    fn scroll_extent(&self) -> Option<(f64, f64)> {
        self.scroll_extent
    }

    fn is_dragging(&self) -> bool {
        self.dragging
    }

    fn clock(&self) -> f64 {
        self.clock
    }

    fn click_count(&self) -> u8 {
        self.click_count
    }
}

/// 滚动容器的可滚动范围 `(下限, 上限)`，按声明轴向取。
pub(super) fn scroll_extent_of(node: &Node) -> (f64, f64) {
    let Some((axis, _)) = node.data.scroll() else {
        return (0.0, 0.0);
    };
    (0.0, scrollable_extent(axis, node.layout.size, node.layout.content_size))
}
