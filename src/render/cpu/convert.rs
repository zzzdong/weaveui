//! 颜色 / 渐变 / 滤镜 / 混合模式的 vello 翻译。
//!
//! 只做"值 → vello paint"的纯换算，不持有渲染状态。

use kurbo::Point as VPoint;
use vello_cpu::RenderContext;
use vello_cpu::peniko::color::AlphaColor;

use crate::geom::Color;
use crate::render::{BlendMode, ColorMatrix, Fill, GradientSpread, GradientStop};

use super::pixmap_to_premul;

/// Convert a render color to a vello color (channels used as-is; node / layer opacity is a
/// separate compositing-layer concern, never baked into the color).
pub(super) fn vello_color(c: &Color) -> AlphaColor<vello_cpu::color::Srgb> {
    AlphaColor::from_rgba8(c.r, c.g, c.b, c.a)
}

/// Build peniko color stops from render gradient stops, baking `matrix` into each stop.
pub(super) fn peniko_stops(stops: &[GradientStop], matrix: ColorMatrix) -> Vec<vello_cpu::peniko::ColorStop> {
    stops
        .iter()
        .map(|s| vello_cpu::peniko::ColorStop {
            offset: s.offset as f32,
            color: vello_cpu::peniko::color::DynamicColor::from_alpha_color(vello_color(&matrix.apply(s.color))),
        })
        .collect()
}

/// Map a render spread mode to peniko's `Extend`.
pub(super) fn to_peniko_extend(spread: GradientSpread) -> vello_cpu::peniko::Extend {
    use vello_cpu::peniko::Extend;
    match spread {
        GradientSpread::Pad => Extend::Pad,
        GradientSpread::Repeat => Extend::Repeat,
        GradientSpread::Reflect => Extend::Reflect,
    }
}

/// Set a gradient paint on `ctx`, keeping gradient coordinates in user space by cancelling the
/// scene transform (mirrors SVG `gradientUnits="userSpaceOnUse"`). A singular scene transform
/// (det = 0) has no meaningful inverse, so identity is used (the gradient follows the shape).
pub(super) fn set_gradient_paint(
    ctx: &mut RenderContext,
    scene_transform: vello_cpu::kurbo::Affine,
    kind: vello_cpu::peniko::GradientKind,
    stops: &[GradientStop],
    spread: GradientSpread,
    matrix: ColorMatrix,
) {
    use vello_cpu::peniko::{ColorStops, Gradient, InterpolationAlphaSpace, color::ColorSpaceTag, color::HueDirection};
    let stops_vec = peniko_stops(stops, matrix);
    let gradient = Gradient {
        kind,
        extend: to_peniko_extend(spread),
        interpolation_cs: ColorSpaceTag::Srgb,
        hue_direction: HueDirection::default(),
        // 直通（非预乘）alpha 插值：与 SVG `<stop>` 的规范语义及 `scene::sample_stops`（IR 端
        // sweep 楔形采样）一致。默认的 `Premultiplied` 会让半透明 stop 在两后端产生色差。
        interpolation_alpha_space: InterpolationAlphaSpace::Unpremultiplied,
        stops: ColorStops::from(stops_vec.as_slice()),
    };
    if scene_transform.determinant().abs() > 1e-12 {
        ctx.set_paint_transform(scene_transform.inverse());
    } else {
        ctx.set_paint_transform(vello_cpu::kurbo::Affine::IDENTITY);
    }
    ctx.set_paint(gradient);
}

/// Set `fill` as the paint on `ctx` (solid / linear / radial / sweep gradient), with user-space
/// gradient coordinates. Sketch fills degrade to their pen colour (they are drawn as strokes
/// elsewhere).
pub(super) fn apply_fill(
    ctx: &mut RenderContext,
    scene_transform: vello_cpu::kurbo::Affine,
    fill: &Fill,
    matrix: ColorMatrix,
) {
    use vello_cpu::peniko::{GradientKind, LinearGradientPosition, RadialGradientPosition, SweepGradientPosition};
    match fill {
        Fill::Solid(c) => ctx.set_paint(vello_color(&matrix.apply(*c))),
        Fill::LinearGradient(g) => {
            let kind = GradientKind::Linear(LinearGradientPosition::new(
                VPoint::new(g.start.x, g.start.y),
                VPoint::new(g.end.x, g.end.y),
            ));
            set_gradient_paint(ctx, scene_transform, kind, &g.stops, g.spread, matrix);
        }
        Fill::RadialGradient(g) => {
            let kind = GradientKind::Radial(RadialGradientPosition::new(
                VPoint::new(g.center.x, g.center.y),
                g.radius as f32,
            ));
            set_gradient_paint(ctx, scene_transform, kind, &g.stops, g.spread, matrix);
        }
        Fill::SweepGradient(g) => {
            let kind = GradientKind::Sweep(SweepGradientPosition::new(
                VPoint::new(g.center.x, g.center.y),
                g.start_angle as f32,
                g.end_angle as f32,
            ));
            set_gradient_paint(ctx, scene_transform, kind, &g.stops, g.spread, matrix);
        }
        Fill::Sketch(sf) => ctx.set_paint(vello_color(&matrix.apply(sf.color))),
        Fill::Image(f) => {
            if f.image.width() == 0 || f.image.height() == 0 {
                return;
            }
            use vello_cpu::peniko::{Extend, ImageSampler};
            let (iw, ih) = (f.image.width() as f64, f.image.height() as f64);
            let brush = vello_cpu::Image {
                image: vello_cpu::ImageSource::Pixmap(std::sync::Arc::new(pixmap_to_premul(&f.image))),
                // The tile repeats across the shape.
                sampler: ImageSampler {
                    x_extend: Extend::Repeat,
                    y_extend: Extend::Repeat,
                    ..Default::default()
                },
            };
            // `tile` is one cell in user space: map user space back to image pixels, then cancel
            // the scene transform (the same convention as the gradients above).
            let sx = if f.tile.width().abs() > 1e-12 {
                f.tile.width() / iw
            } else {
                1.0
            };
            let sy = if f.tile.height().abs() > 1e-12 {
                f.tile.height() / ih
            } else {
                1.0
            };
            let user_to_image = vello_cpu::kurbo::Affine::translate((-f.tile.min_x(), -f.tile.min_y()))
                * vello_cpu::kurbo::Affine::scale_non_uniform(1.0 / sx, 1.0 / sy);
            let to_paint = if scene_transform.determinant().abs() > 1e-12 {
                user_to_image * scene_transform.inverse()
            } else {
                user_to_image
            };
            ctx.set_paint_transform(to_paint);
            ctx.set_paint(brush);
        }
    }
}

/// Map a render [`Filter`](crate::render::Filter) to a vello filter (a single primitive;
/// vello's filter graphs are not yet implemented).
pub(super) fn to_vello_filter(filter: &crate::render::Filter) -> vello_cpu::filter_effects::Filter {
    use vello_cpu::filter_effects::{Filter as VFilter, FilterFunction, FilterPrimitive};
    match filter {
        crate::render::Filter::Blur { std_dev } => VFilter::from_function(FilterFunction::Blur {
            radius: *std_dev as f32,
        }),
        crate::render::Filter::DropShadow { dx, dy, std_dev, color } => {
            VFilter::from_primitive(FilterPrimitive::DropShadow {
                dx: *dx as f32,
                dy: *dy as f32,
                std_deviation: *std_dev as f32,
                color: vello_color(color),
                edge_mode: Default::default(),
            })
        }
    }
}

/// Map a render [`BlendMode`] to peniko's blend mode (mix function + `SrcOver` composition).
pub(super) fn to_peniko_blend(mode: BlendMode) -> vello_cpu::peniko::BlendMode {
    use vello_cpu::peniko::{BlendMode as PenikoBlend, Compose, Mix};
    let mix = match mode {
        BlendMode::Normal => Mix::Normal,
        BlendMode::Multiply => Mix::Multiply,
        BlendMode::Screen => Mix::Screen,
        BlendMode::Overlay => Mix::Overlay,
        BlendMode::Darken => Mix::Darken,
        BlendMode::Lighten => Mix::Lighten,
        BlendMode::ColorDodge => Mix::ColorDodge,
        BlendMode::ColorBurn => Mix::ColorBurn,
        BlendMode::HardLight => Mix::HardLight,
        BlendMode::SoftLight => Mix::SoftLight,
        BlendMode::Difference => Mix::Difference,
        BlendMode::Exclusion => Mix::Exclusion,
        BlendMode::Hue => Mix::Hue,
        BlendMode::Saturation => Mix::Saturation,
        BlendMode::Color => Mix::Color,
        BlendMode::Luminosity => Mix::Luminosity,
        // Porter-Duff ops use the identity mix (`Normal`) plus a compose function.
        _ => Mix::Normal,
    };
    let compose = match mode {
        BlendMode::Clear => Compose::Clear,
        BlendMode::Copy => Compose::Copy,
        BlendMode::Dest => Compose::Dest,
        BlendMode::DestOver => Compose::DestOver,
        BlendMode::SrcIn => Compose::SrcIn,
        BlendMode::DestIn => Compose::DestIn,
        BlendMode::SrcOut => Compose::SrcOut,
        BlendMode::DestOut => Compose::DestOut,
        BlendMode::SrcAtop => Compose::SrcAtop,
        BlendMode::DestAtop => Compose::DestAtop,
        BlendMode::Xor => Compose::Xor,
        BlendMode::Plus => Compose::Plus,
        BlendMode::PlusLighter => Compose::PlusLighter,
        _ => Compose::SrcOver,
    };
    PenikoBlend::new(mix, compose)
}
