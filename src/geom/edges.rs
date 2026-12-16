//! 四边厚度（`padding` / `margin` / `border` 的统一载体）。
//!
//! 具名字段取代 `[f64; N]` 下标访问：按边读写走 [`Edge`] 键枚举，穷尽 match
//! 保证非法方向在编译期不可表达，越界从运行时炸弹变成编译错误。

use std::ops::Add;

/// 四条物理边之一（[`Edges`] 的具名键）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Right,
    Bottom,
    Left,
}

/// 上 / 右 / 下 / 左四条边的厚度。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Edges {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Edges {
    /// 四边为零。
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// 按边取值。
    #[must_use]
    pub fn get(self, edge: Edge) -> f64 {
        match edge {
            Edge::Top => self.top,
            Edge::Right => self.right,
            Edge::Bottom => self.bottom,
            Edge::Left => self.left,
        }
    }

    /// 按边写值。
    pub fn set(&mut self, edge: Edge, value: f64) {
        match edge {
            Edge::Top => self.top = value,
            Edge::Right => self.right = value,
            Edge::Bottom => self.bottom = value,
            Edge::Left => self.left = value,
        }
    }

    /// 四边各自取值。
    #[must_use]
    pub const fn new(top: f64, right: f64, bottom: f64, left: f64) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// 四边同值。
    #[must_use]
    pub const fn all(value: f64) -> Self {
        Self::new(value, value, value, value)
    }

    /// 上下同值、左右同值。
    #[must_use]
    pub const fn symmetric(vertical: f64, horizontal: f64) -> Self {
        Self::new(vertical, horizontal, vertical, horizontal)
    }

    /// 左右之和（内容盒宽度扣减量）。
    #[must_use]
    pub fn horizontal(self) -> f64 {
        self.left + self.right
    }

    /// 上下之和（内容盒高度扣减量）。
    #[must_use]
    pub fn vertical(self) -> f64 {
        self.top + self.bottom
    }

    /// 四边是否全为零。
    #[must_use]
    pub fn is_zero(self) -> bool {
        self == Self::ZERO
    }
}

impl Add for Edges {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(
            self.top + rhs.top,
            self.right + rhs.right,
            self.bottom + rhs.bottom,
            self.left + rhs.left,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sets_every_edge() {
        let e = Edges::all(4.0);
        assert_eq!((e.top, e.right, e.bottom, e.left), (4.0, 4.0, 4.0, 4.0));
        assert_eq!(e.horizontal(), 8.0);
        assert_eq!(e.vertical(), 8.0);
    }

    #[test]
    fn symmetric_splits_by_axis() {
        let e = Edges::symmetric(2.0, 6.0);
        assert_eq!(e.vertical(), 4.0);
        assert_eq!(e.horizontal(), 12.0);
    }

    #[test]
    fn add_composes_edge_wise() {
        let sum = Edges::symmetric(1.0, 2.0) + Edges::symmetric(3.0, 4.0);
        assert_eq!(sum, Edges::symmetric(4.0, 6.0));
    }

    #[test]
    fn zero_is_recognised() {
        assert!(Edges::ZERO.is_zero());
        assert!(!Edges::all(0.5).is_zero());
    }
}
