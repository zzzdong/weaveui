//! 滑块的几何：命中换算与绘制共用同一组纯函数。
//!
//! 与 `scrollbar.rs` 同理：行为和绘制各写一遍 `(x - 半把手) / 行程` 与它的逆运算，
//! 改一处必然忘另一处。这里只依赖 `geom` 与声明值类型，符合 §1.3 的依赖纪律。

use crate::geom::Rect;

use super::data::SliderSpec;

/// 把手中心的可移动行程。
#[must_use]
pub fn travel(bounds: Rect, spec: &SliderSpec) -> f64 {
    (bounds.width() - spec.thumb_size).max(0.0)
}

/// 当前值在量程中的比例 `[0, 1]`。
#[must_use]
pub fn ratio(spec: &SliderSpec, value: f64) -> f64 {
    if spec.max > spec.min {
        ((value - spec.min) / (spec.max - spec.min)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// 指针 x 对应的值：把手中心跟手，越界夹紧；非法量程退化为 `min`。
#[must_use]
pub fn value_from(bounds: Rect, spec: &SliderSpec, x: f64) -> f64 {
    if !spec.min.is_finite() || !spec.max.is_finite() || spec.max <= spec.min {
        return spec.min;
    }
    let span = travel(bounds, spec);
    let position = if span <= 0.0 {
        0.0
    } else {
        ((x - bounds.min_x() - spec.thumb_size / 2.0) / span).clamp(0.0, 1.0)
    };
    spec.min + (spec.max - spec.min) * position
}

/// 当前值对应的把手中心 x（绘制填充段与把手都用它）。
#[must_use]
pub fn thumb_center(bounds: Rect, spec: &SliderSpec, value: f64) -> f64 {
    bounds.min_x() + spec.thumb_size / 2.0 + travel(bounds, spec) * ratio(spec, value)
}

/// 滑块实际绘制范围：轨道盒 + 把手高出轨道的部分 + 描边的一半。
///
/// 把手可以比轨道高，只按布局盒登记损伤会让拖动时把手留在旧像素上。
#[must_use]
pub fn paint_bounds(bounds: Rect, spec: &SliderSpec) -> Rect {
    let border = spec.thumb_border_width.max(0.0) / 2.0;
    let vertical = ((spec.thumb_size - bounds.height()) / 2.0).max(0.0) + border;
    bounds.inflate(border, vertical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Color;

    fn spec() -> SliderSpec {
        SliderSpec {
            min: 0.0,
            max: 100.0,
            value: 0.0,
            thumb_size: 10.0,
            fill_color: Color::BLACK,
            thumb_color: Color::WHITE,
            thumb_border_width: 2.0,
        }
    }

    #[test]
    fn pointer_position_maps_to_the_value_range() {
        let bounds = crate::geom::rect(0.0, 0.0, 110.0, 20.0); // 行程 = 110 - 10 = 100
        assert_eq!(value_from(bounds, &spec(), 0.0), 0.0);
        // 把手中心在 x = 5 + ratio * 100，所以中点是 x = 55
        assert!((value_from(bounds, &spec(), 55.0) - 50.0).abs() < 0.001);
        assert_eq!(value_from(bounds, &spec(), 110.0), 100.0);
    }

    #[test]
    fn values_outside_the_track_are_clamped() {
        let bounds = crate::geom::rect(10.0, 0.0, 110.0, 20.0);
        assert_eq!(value_from(bounds, &spec(), -50.0), 0.0);
        assert_eq!(value_from(bounds, &spec(), 999.0), 100.0);
    }

    #[test]
    fn degenerate_ranges_do_not_divide_by_zero() {
        let bounds = crate::geom::rect(0.0, 0.0, 110.0, 20.0);
        let flat = SliderSpec {
            min: 5.0,
            max: 5.0,
            ..spec()
        };
        assert_eq!(value_from(bounds, &flat, 60.0), 5.0);

        let inverted = SliderSpec {
            min: 10.0,
            max: 0.0,
            ..spec()
        };
        assert_eq!(value_from(bounds, &inverted, 60.0), 10.0);
    }

    #[test]
    fn paint_bounds_covers_the_thumb_outside_the_track() {
        // 轨道高 4，测试把手 10，描边 2 → 上下各扩 3 + 1。
        let bounds = crate::geom::rect(0.0, 10.0, 100.0, 4.0);
        let out = paint_bounds(bounds, &spec());
        assert_eq!(out.min_y(), 6.0);
        assert_eq!(out.max_y(), 18.0);
        assert_eq!(out.min_x(), -1.0);
        assert_eq!(out.max_x(), 101.0);
    }

    #[test]
    fn hit_testing_and_drawing_share_one_mapping() {
        let bounds = crate::geom::rect(0.0, 0.0, 110.0, 20.0);
        let spec = spec();
        for value in [0.0, 13.0, 50.0, 87.5, 100.0] {
            let center = thumb_center(bounds, &spec, value);
            assert!((value_from(bounds, &spec, center) - value).abs() < 0.001);
        }
    }
}
