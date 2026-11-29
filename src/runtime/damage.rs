//! 损伤：单个并集矩形，口径是**物理像素**。
//!
//! 逻辑矩形进 `Damage` 前必须经 `to_physical`（漏这一步在 DPI≠1 时会让重画区域缩水）。

use crate::geom::{Rect, to_physical};

/// 本帧待重画的物理区域。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Damage {
    region: Option<Rect>,
}

impl Damage {
    /// 并入一块物理矩形。
    pub fn mark(&mut self, rect: Rect) {
        if rect.is_zero_area() {
            return;
        }
        self.region = Some(self.region.map_or(rect, |existing| existing.union(rect)));
    }

    /// 并入一块逻辑矩形（按 DPI 缩放并向外取整）。
    pub fn mark_logical(&mut self, rect: Rect, scale: f64) {
        self.mark(to_physical(rect, scale));
    }

    /// 取出并清空；`None` 表示静止帧，不建 Scene、不光栅化、不 present。
    pub fn take(&mut self) -> Option<Rect> {
        self.region.take()
    }

    /// 当前区域（只读）。
    #[must_use]
    pub fn region(&self) -> Option<Rect> {
        self.region
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_rectangles_are_ignored() {
        let mut damage = Damage::default();
        damage.mark(Rect::ZERO);
        assert_eq!(damage.take(), None);
    }

    #[test]
    fn regions_are_unioned() {
        let mut damage = Damage::default();
        damage.mark(crate::geom::rect(0.0, 0.0, 10.0, 10.0));
        damage.mark(crate::geom::rect(20.0, 0.0, 10.0, 10.0));
        assert_eq!(damage.region(), Some(crate::geom::rect(0.0, 0.0, 30.0, 10.0)));
        assert_eq!(damage.take(), Some(crate::geom::rect(0.0, 0.0, 30.0, 10.0)));
        assert_eq!(damage.take(), None);
    }

    #[test]
    fn logical_rectangles_become_physical_pixels() {
        let mut damage = Damage::default();
        damage.mark_logical(crate::geom::rect(1.5, 2.25, 10.0, 4.0), 2.0);
        assert_eq!(
            damage.region(),
            Some(to_physical(crate::geom::rect(1.5, 2.25, 10.0, 4.0), 2.0))
        );
    }
}
