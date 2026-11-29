//! 滚动条的几何：绘制、命中与拖动**共用同一份度量**，轴向由 `ScrollAxis` 决定。
//!
//! 放在 `dom` 而不是 `scene`：场景要用它绘制，Runtime 要用它做命中优先级，
//! 原语要用它把拖动换算成偏移。三处各写一遍公式必然会错位（改一处忘两处），
//! 所以收敛成一个纯函数；它只依赖 `geom`，符合 `docs/WIDGET-DOM.md` 的依赖纪律。

use crate::geom::{Point, Rect, Size, rect};

use super::data::{ScrollAxis, ScrollbarDecl, ScrollbarVisibility};

/// 滑块最小长度：太短就点不住了。
const MIN_THUMB: f64 = 24.0;

/// 一次滚动条布局的结果（窗口绝对坐标）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarMetrics {
    /// 轴向。
    pub axis: ScrollAxis,
    /// 轨道矩形。
    pub track: Rect,
    /// 滑块矩形。
    pub thumb: Rect,
    /// 可滚动上限（内容长度 − 视口长度）。
    pub max_offset: f64,
    /// 滑块可移动行程（轨道长 − 滑块长）。
    pub travel: f64,
}

impl ScrollbarMetrics {
    /// 坐标是否落在轨道上。
    ///
    /// 滚动条按"覆盖层"处理：命中优先于内容，否则边缘那几个像素永远点不到。
    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        self.track.contains(point)
    }

    /// 指针位置对应的目标偏移：滑块中心跟手（点轨道即跳转）。
    #[must_use]
    pub fn offset_at(&self, point: Point) -> f64 {
        if self.travel <= 0.0 || self.max_offset <= 0.0 {
            return 0.0;
        }
        let position = (self.axis_coord(point) - self.axis_start() - self.thumb_len() / 2.0) / self.travel;
        position.clamp(0.0, 1.0) * self.max_offset
    }

    /// 拖动中的目标偏移：`grab` 是按下时的轴坐标，`start_offset` 是当时的偏移。
    #[must_use]
    pub fn offset_dragged(&self, point: Point, grab: f64, start_offset: f64) -> f64 {
        if self.travel <= 0.0 {
            return start_offset;
        }
        start_offset + (self.axis_coord(point) - grab) / self.travel * self.max_offset
    }

    /// 指针在主轴上的坐标。
    #[must_use]
    pub fn axis_coord(&self, point: Point) -> f64 {
        match self.axis {
            ScrollAxis::Vertical => point.y,
            ScrollAxis::Horizontal => point.x,
        }
    }

    fn axis_start(&self) -> f64 {
        match self.axis {
            ScrollAxis::Vertical => self.track.min_y(),
            ScrollAxis::Horizontal => self.track.min_x(),
        }
    }

    fn thumb_len(&self) -> f64 {
        match self.axis {
            ScrollAxis::Vertical => self.thumb.height(),
            ScrollAxis::Horizontal => self.thumb.width(),
        }
    }
}

/// 沿主轴的可滚动上限；滚动条几何、命中与运行时范围都从这里取。
#[must_use]
pub fn scrollable_extent(axis: ScrollAxis, viewport: Size, content: Size) -> f64 {
    match axis {
        ScrollAxis::Vertical => (content.height - viewport.height).max(0.0),
        ScrollAxis::Horizontal => (content.width - viewport.width).max(0.0),
    }
}

/// 计算滚动条几何；`None` 表示这一轮**没有滚动条**（不绘制、不命中、不占位）。
///
/// 竖直滚动条贴右边缘、水平滚动条贴下边缘，厚度都是 `config.width`。
#[must_use]
pub fn metrics(
    viewport: Rect,
    content: Size,
    offset: f64,
    axis: ScrollAxis,
    config: &ScrollbarDecl,
) -> Option<ScrollbarMetrics> {
    if config.visibility == ScrollbarVisibility::Hidden
        || config.width <= 0.0
        || viewport.width() <= 0.0
        || viewport.height() <= 0.0
    {
        return None;
    }

    let max_offset = scrollable_extent(axis, viewport.size(), content);
    if max_offset <= 0.0 && config.visibility == ScrollbarVisibility::Auto {
        return None;
    }

    let thickness = config.width.min(match axis {
        ScrollAxis::Vertical => viewport.width(),
        ScrollAxis::Horizontal => viewport.height(),
    });
    let track = match axis {
        ScrollAxis::Vertical => rect(
            viewport.max_x() - thickness,
            viewport.min_y(),
            thickness,
            viewport.height(),
        ),
        ScrollAxis::Horizontal => rect(
            viewport.min_x(),
            viewport.max_y() - thickness,
            viewport.width(),
            thickness,
        ),
    };

    let (viewport_len, content_len) = match axis {
        ScrollAxis::Vertical => (viewport.height(), content.height),
        ScrollAxis::Horizontal => (viewport.width(), content.width),
    };
    let thumb_len = if content_len <= 0.0 {
        viewport_len
    } else {
        (viewport_len * viewport_len / content_len.max(1.0))
            .max(MIN_THUMB)
            .min(viewport_len)
    };
    let travel = (viewport_len - thumb_len).max(0.0);
    let ratio = if max_offset > 0.0 {
        (offset / max_offset).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let shift = travel * ratio;
    let thumb = match axis {
        ScrollAxis::Vertical => rect(track.min_x(), viewport.min_y() + shift, thickness, thumb_len),
        ScrollAxis::Horizontal => rect(viewport.min_x() + shift, track.min_y(), thumb_len, thickness),
    };

    Some(ScrollbarMetrics {
        axis,
        track,
        thumb,
        max_offset,
        travel,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> ScrollbarDecl {
        ScrollbarDecl {
            width: 8.0,
            ..ScrollbarDecl::default()
        }
    }

    #[test]
    fn content_that_fits_has_no_scrollbar_by_default() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        for axis in [ScrollAxis::Vertical, ScrollAxis::Horizontal] {
            assert!(metrics(viewport, Size::new(100.0, 50.0), 0.0, axis, &config()).is_none());
        }
    }

    #[test]
    fn always_visibility_keeps_the_track_with_a_full_thumb() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        let config = ScrollbarDecl {
            visibility: ScrollbarVisibility::Always,
            ..config()
        };
        let metrics = metrics(viewport, Size::new(100.0, 20.0), 0.0, ScrollAxis::Vertical, &config).expect("始终显示");
        assert_eq!(metrics.track.width(), 8.0);
        assert_eq!(metrics.thumb.height(), 50.0, "内容放得下时滑块撑满轨道");
        assert_eq!(metrics.travel, 0.0);
    }

    #[test]
    fn hidden_visibility_never_produces_metrics() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        let config = ScrollbarDecl {
            visibility: ScrollbarVisibility::Hidden,
            ..config()
        };
        assert!(metrics(viewport, Size::new(100.0, 500.0), 0.0, ScrollAxis::Vertical, &config).is_none());
    }

    #[test]
    fn vertical_thumb_tracks_the_offset_and_stays_inside_the_track() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        let content = Size::new(100.0, 200.0);
        let top = metrics(viewport, content, 0.0, ScrollAxis::Vertical, &config()).expect("有滚动条");
        assert_eq!(top.thumb.min_y(), 0.0);
        assert_eq!(top.track.min_x(), 92.0, "竖直滚动条贴右边缘");
        let bottom = metrics(viewport, content, 150.0, ScrollAxis::Vertical, &config()).expect("有滚动条");
        assert!((bottom.thumb.max_y() - 50.0).abs() < 0.001, "到底时滑块贴住轨道底部");
        assert!((top.max_offset - 150.0).abs() < 0.001);
    }

    #[test]
    fn horizontal_thumb_sits_on_the_bottom_edge() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        let content = Size::new(400.0, 50.0);
        let left = metrics(viewport, content, 0.0, ScrollAxis::Horizontal, &config()).expect("有滚动条");
        assert_eq!(left.track.height(), 8.0);
        assert_eq!(left.track.min_y(), 42.0, "水平滚动条贴下边缘");
        assert_eq!(left.track.width(), 100.0);
        assert_eq!(left.thumb.width(), 25.0, "滑块长度 = 视口长²/内容长，且不小于最小长度");
        assert!((left.max_offset - 300.0).abs() < 0.001);

        let right = metrics(viewport, content, 300.0, ScrollAxis::Horizontal, &config()).expect("有滚动条");
        assert!((right.thumb.max_x() - 100.0).abs() < 0.001, "到底时滑块贴住右端");
    }

    #[test]
    fn clicking_the_track_maps_to_an_offset_on_either_axis() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        let vertical =
            metrics(viewport, Size::new(100.0, 200.0), 0.0, ScrollAxis::Vertical, &config()).expect("有滚动条");
        assert_eq!(vertical.offset_at(Point::new(96.0, 0.0)), 0.0);
        assert!((vertical.offset_at(Point::new(96.0, 50.0)) - vertical.max_offset).abs() < 0.001);
        assert!(vertical.contains(Point::new(98.0, 25.0)));
        assert!(!vertical.contains(Point::new(50.0, 25.0)));

        let horizontal =
            metrics(viewport, Size::new(400.0, 50.0), 0.0, ScrollAxis::Horizontal, &config()).expect("有滚动条");
        assert_eq!(horizontal.offset_at(Point::new(0.0, 46.0)), 0.0);
        assert!((horizontal.offset_at(Point::new(100.0, 46.0)) - horizontal.max_offset).abs() < 0.001);
        assert!(horizontal.contains(Point::new(50.0, 46.0)));
        assert!(!horizontal.contains(Point::new(50.0, 20.0)));
    }

    #[test]
    fn dragging_maps_delta_along_the_axis_only() {
        let viewport = crate::geom::rect(0.0, 0.0, 100.0, 50.0);
        let horizontal =
            metrics(viewport, Size::new(400.0, 50.0), 0.0, ScrollAxis::Horizontal, &config()).expect("有滚动条");
        // 滑块行程 75：从滑块中心 12.5 拖到 87.5 正好走完 max_offset
        let moved = horizontal.offset_dragged(Point::new(87.5, 46.0), 12.5, 0.0);
        assert!((moved - horizontal.max_offset).abs() < 0.001);
        // 竖直方向的移动不参与水平拖动
        let same = horizontal.offset_dragged(Point::new(12.5, 10.0), 12.5, 0.0);
        assert_eq!(same, 0.0);
    }
}
