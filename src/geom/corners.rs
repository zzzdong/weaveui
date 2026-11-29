//! 四角圆角半径。

use super::Size;

/// 左上 / 右上 / 右下 / 左下四个角的半径（f64，逻辑像素）。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Corners {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

impl Corners {
    /// 直角。
    pub const ZERO: Self = Self {
        top_left: 0.0,
        top_right: 0.0,
        bottom_right: 0.0,
        bottom_left: 0.0,
    };

    /// 四角各自取值。
    #[must_use]
    pub const fn new(top_left: f64, top_right: f64, bottom_right: f64, bottom_left: f64) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// 四角同值。
    #[must_use]
    pub const fn all(radius: f64) -> Self {
        Self::new(radius, radius, radius, radius)
    }

    /// 每角上限截断（负值归零）。
    #[must_use]
    pub fn clamp_to(self, max: f64) -> Self {
        let max = max.max(0.0);
        Self::new(
            self.top_left.clamp(0.0, max),
            self.top_right.clamp(0.0, max),
            self.bottom_right.clamp(0.0, max),
            self.bottom_left.clamp(0.0, max),
        )
    }

    /// 按盒子尺寸归一化，保证相邻圆角不互相穿插（近似 CSS 规则）。
    ///
    /// 若任一"相邻两角之和"超过对应边长，则全体按同一因子缩小，
    /// 使 `tl + tr <= width`、`bl + br <= width`、`tl + bl <= height`、`tr + br <= height` 同时成立。
    #[must_use]
    pub fn normalized(self, size: Size) -> Self {
        let pairs = [
            (self.top_left + self.top_right, size.width),
            (self.bottom_left + self.bottom_right, size.width),
            (self.top_left + self.bottom_left, size.height),
            (self.top_right + self.bottom_right, size.height),
        ];

        let mut factor = 1.0_f64;
        for (sum, extent) in pairs {
            if sum > extent && sum > 0.0 {
                factor = factor.min(extent / sum);
            }
        }

        if factor >= 1.0 {
            // 不需要缩放，但要把负半径归零。
            return self.clamp_to(f64::INFINITY);
        }
        Self::new(
            self.top_left * factor,
            self.top_right * factor,
            self.bottom_right * factor,
            self.bottom_left * factor,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sets_every_corner() {
        let c = Corners::all(6.0);
        assert_eq!(c, Corners::new(6.0, 6.0, 6.0, 6.0));
    }

    #[test]
    fn clamp_to_caps_and_drops_negatives() {
        let c = Corners::new(-2.0, 5.0, 50.0, 10.0).clamp_to(8.0);
        assert_eq!(c, Corners::new(0.0, 5.0, 8.0, 8.0));
    }

    #[test]
    fn normalized_shrinks_oversized_corners() {
        // 20×20 的盒子，四角各 20：相邻和 40 > 20 ⇒ 因子 0.5
        let c = Corners::all(20.0).normalized(Size::new(20.0, 20.0));
        assert_eq!(c, Corners::all(10.0));
        assert!(c.top_left + c.top_right <= 20.0);
    }

    #[test]
    fn normalized_leaves_fitting_corners_alone() {
        let c = Corners::all(4.0).normalized(Size::new(100.0, 40.0));
        assert_eq!(c, Corners::all(4.0));
    }

    #[test]
    fn normalized_on_zero_size_box_gives_zero() {
        let c = Corners::all(8.0).normalized(Size::ZERO);
        assert_eq!(c, Corners::ZERO);
    }
}
