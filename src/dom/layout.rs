//! 几何结果：布局层回写的派生数据，不参与声明与状态的比较。

use crate::geom::{Point, Rect, Size};

/// 上次布局求解的结果（窗口绝对坐标）。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Layout {
    /// 绝对原点。
    pub origin: Point,
    /// 盒子尺寸。
    pub size: Size,
    /// 内容尺寸（滚动容器用于计算可滚动范围）。
    pub content_size: Size,
    /// 子树包围盒：自身与全部后代的并集（世界坐标，只含布局盒、不含绘制外扩）。
    ///
    /// 由布局引擎在写回时自底向上累加，命中用它做空间剪枝。空矩形表示「尚未布局」，
    /// 此时命中退回全遍历。
    pub(crate) subtree: Rect,
    /// 子树内是否存在视觉变换（自身或任意后代）。
    ///
    /// [`Layout::subtree`] 只累加布局盒、不含变换；子树里有变换时渲染位置会偏离
    /// 布局位置，命中剪枝必须退回全遍历。由布局引擎写回时自底向上聚合。
    pub(crate) subtree_has_transform: bool,
}

impl Layout {
    /// 包围盒（半开区间）。
    #[must_use]
    pub fn bounds(&self) -> Rect {
        crate::geom::rect(self.origin.x, self.origin.y, self.size.width, self.size.height)
    }

    /// 子树包围盒（本节点 + 全部后代的布局盒并集）。
    #[must_use]
    pub fn subtree_bounds(&self) -> Rect {
        self.subtree
    }

    /// 两轴尺寸是否已定：布局脏冒泡的停止条件。
    #[must_use]
    pub fn size_is_stable(&self) -> bool {
        self.size.width > 0.0 && self.size.height > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_use_absolute_origin() {
        let layout = Layout {
            origin: Point::new(10.0, 20.0),
            size: Size::new(30.0, 40.0),
            ..Layout::default()
        };
        assert_eq!(layout.bounds(), crate::geom::rect(10.0, 20.0, 30.0, 40.0));
        assert!(layout.size_is_stable());
    }

    #[test]
    fn unresolved_layout_is_not_stable() {
        let layout = Layout {
            size: Size::new(0.0, 40.0),
            ..Layout::default()
        };
        assert!(!layout.size_is_stable());
    }
}
