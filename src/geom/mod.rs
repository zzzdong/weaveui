//! 几何层：全库**唯一**的坐标与几何原语，底座是 `kurbo` 的 `f64` 类型。
//!
//! 布局、命中、损伤、渲染 IR、文本排版全部共用这一套 `Point` / `Rect` / `Size` / `Vec2` /
//! `Affine`：它们直接重导出 kurbo 的同名类型，与 vello_cpu / parley 内部的 kurbo 同版本，
//! 零成本互操作，不存在“布局 f32 / 绘制 f64”的两套坐标。
//!
//! 三条与设计文档绑定的约定：
//!
//! 1. [`Rect`] 是**半开区间**（`[min, max)`）：[`intersects`] 要求正面积重叠，
//!    相邻贴边不算相交，命中测试右下边界不命中（kurbo 自带 `contains` 即此语义）。
//! 2. [`Affine`] 的矩阵布局与 CSS / kurbo 一致，`self * other` 表示先应用 `other` 再应用 `self`。
//! 3. [`Color`] 是 8 位**非预乘** RGBA；颜色不进几何管线（换色只重画，不重排）。
//!
//! 矩形以“左上角 + 宽高”构造时用 [`rect`]（kurbo 的 `Rect::new` 是 `min/max` 语义）。

mod color;
mod corners;
mod edges;
mod ops;

pub use color::Color;
pub use corners::Corners;
pub use edges::{Edge, Edges};
pub use ops::{around, intersection, intersects, is_identity, round_out};

// ——— kurbo 几何词汇表：显式枚举（kurbo 0.13 稳定集合）———
pub use kurbo::{
    Affine, Arc, Axis, BezPath, Circle, CircleSegment, CubicBez, Ellipse, Insets, Line, PathEl, Point, QuadBez, Rect,
    RoundedRect, RoundedRectRadii, Shape, Size, Triangle, Vec2,
};

/// 以左上角 `(x, y)` 与宽高构造矩形。
///
/// kurbo 的 [`Rect::new`] 是 `min/max` 语义，和“原点 + 尺寸”的调用点混用极易出错；
/// 这个函数是库里唯一允许的 `xywh` 构造入口。
#[must_use]
pub fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::from_origin_size(Point::new(x, y), Size::new(width, height))
}

/// 判定“近似恒等”的容差。动画每帧累加会产生浮点残留，因此用容差而非逐位比较。
pub const IDENTITY_EPS: f64 = 1.0e-9;

/// 物理像素对齐：把逻辑坐标换算成设备像素并**向外**取整。
///
/// 这是 DESIGN §5.6 的唯一口径实现：先乘 `dpi_scale`，再向外取整，
/// 保证覆盖原面积（向内取整会切掉 AA 半像素，重放后出现细缝）。
#[must_use]
pub fn to_physical(r: Rect, dpi_scale: f64) -> Rect {
    round_out(rect(
        r.min_x() * dpi_scale,
        r.min_y() * dpi_scale,
        r.width() * dpi_scale,
        r.height() * dpi_scale,
    ))
}

/// 尺寸的物理像素口径：与 [`to_physical`] 一样向外取整，用来分配帧缓冲。
#[must_use]
pub fn to_physical_size(size: Size, dpi_scale: f64) -> Size {
    Size::new(
        (size.width * dpi_scale).ceil().max(0.0),
        (size.height * dpi_scale).ceil().max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_physical_scales_and_expands() {
        let r = rect(1.5, 2.25, 10.0, 4.0);
        let p = to_physical(r, 2.0);
        assert_eq!(p, Rect::new(3.0, 4.0, 23.0, 13.0));
        assert!(p.contains_rect(to_physical(r, 2.0)));
    }

    #[test]
    fn to_physical_covers_fractional_pixels() {
        let p = to_physical(rect(0.4, 0.4, 1.2, 1.2), 1.0);
        assert_eq!(p, Rect::new(0.0, 0.0, 2.0, 2.0));
    }

    #[test]
    fn physical_size_uses_the_same_outward_rounding() {
        let size = to_physical_size(Size::new(10.4, 20.1), 1.5);
        assert_eq!(size, Size::new(16.0, 31.0));
    }
}
