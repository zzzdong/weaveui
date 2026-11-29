//! kurbo 之上**仅剩**的语义补充。
//!
//! 这里只收录 kurbo 没有、且库内必须保持单一真源的操作。凡是 kurbo 已有等价能力的，
//! 一律直接用原生方法，不再包一层：
//!
//! | 原扩展 | kurbo 原生 |
//! |---|---|
//! | `contains_point` | [`Rect::contains`] |
//! | `translate` | `rect + delta`（`Add<Vec2> for Rect`） |
//! | `transform_rect` | [`Affine::transform_rect_bbox`] |
//! | `expand_by(by)` | [`Rect::inflate`]`(by, by)` |
//! | `is_empty` | `rect.width() <= 0.0 || rect.height() <= 0.0` |
//!
//! 刻意用**自由函数**而不是扩展 trait：trait 方法会被 kurbo 未来新增的同名固有方法
//! 静默遮蔽，而下面这些语义（半开区间、向外取整、近似恒等）不能被悄悄换掉。

use kurbo::{Affine, Point, Rect};

use super::IDENTITY_EPS;

/// 半开区间意义下的**正面积**交集；贴边（无面积）返回 `None`。
///
/// kurbo 的 [`Rect::intersect`] 在不相交时会返回一个反向矩形，不能直接用
/// `is_zero_area` 判空；这里把“有效交集”收敛成一个 Option。
#[must_use]
pub fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let out = a.intersect(b);
    (out.width() > 0.0 && out.height() > 0.0).then_some(out)
}

/// 是否正面积重叠（贴边不算）。
///
/// kurbo 的 [`Rect::overlaps`] 把共享边也算重叠，与损伤/剔除的半开口径不同，
/// 因此不能替换。
#[must_use]
pub fn intersects(a: Rect, b: Rect) -> bool {
    intersection(a, b).is_some()
}

/// **向外**取整到整数网格：结果保证覆盖原矩形。
///
/// 物理像素对齐的唯一口径：先换算再向外取整，向内取整会切掉 AA 半像素，
/// 重放后出现细缝。
#[must_use]
pub fn round_out(r: Rect) -> Rect {
    Rect::new(r.min_x().floor(), r.min_y().floor(), r.max_x().ceil(), r.max_y().ceil())
}

/// 仿射变换是否近似恒等（按 [`IDENTITY_EPS`] 逐分量比较）。
///
/// 动画每帧累加会产生浮点残留，因此不能用 `== Affine::IDENTITY` 逐位比较。
#[must_use]
pub fn is_identity(t: &Affine) -> bool {
    let c = t.as_coeffs();
    (c[0] - 1.0).abs() <= IDENTITY_EPS
        && c[1].abs() <= IDENTITY_EPS
        && c[2].abs() <= IDENTITY_EPS
        && (c[3] - 1.0).abs() <= IDENTITY_EPS
        && c[4].abs() <= IDENTITY_EPS
        && c[5].abs() <= IDENTITY_EPS
}

/// 以 `origin` 为不动点的变换：`T(origin) * t * T(-origin)`。
///
/// kurbo 只有 `scale_about` / `rotate_about` 这类特例，没有一般组合。
#[must_use]
pub fn around(t: Affine, origin: Point) -> Affine {
    Affine::translate(origin.to_vec2()) * t * Affine::translate(-origin.to_vec2())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::rect;

    #[test]
    fn half_open_means_neighbours_do_not_intersect() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(10.0, 0.0, 10.0, 10.0);
        assert!(!intersects(a, b), "贴边不算重叠（避免重复光栅化）");
        assert_eq!(intersection(a, b), None);
        assert!(intersects(a, rect(9.5, 0.0, 10.0, 10.0)));
        // kurbo 的 overlaps 把贴边算重叠，语义不同，不能替换。
        assert!(a.overlaps(b));
    }

    #[test]
    fn intersection_returns_overlap() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        let b = rect(5.0, 4.0, 10.0, 10.0);
        assert_eq!(intersection(a, b), Some(rect(5.0, 4.0, 5.0, 6.0)));
    }

    #[test]
    fn round_out_covers_the_original() {
        let r = rect(-0.2, 1.3, 10.1, 4.4);
        let rounded = round_out(r);
        assert!(rounded.min_x() <= r.min_x());
        assert!(rounded.min_y() <= r.min_y());
        assert!(rounded.max_x() >= r.max_x());
        assert!(rounded.max_y() >= r.max_y());
        assert_eq!(rounded, Rect::new(-1.0, 1.0, 10.0, 6.0));
    }

    #[test]
    fn affine_identity_and_around() {
        assert!(is_identity(&Affine::IDENTITY));
        assert!(!is_identity(&Affine::translate((0.01, 0.0))));

        let origin = Point::new(30.0, 40.0);
        let t = around(Affine::scale(2.0), origin);
        assert_eq!(t * origin, origin);
        assert_eq!(t * Point::new(35.0, 45.0), Point::new(40.0, 50.0));
    }
}
