//! 画笔：填充 / 描边 / 渐变 / 颜色矩阵 / 混合模式。
//!
//! 这些是**纯值**，只描述"怎么上色"，不含任何几何树或后端知识；
//! 具体落笔由后端把 [`Fill`] / [`Stroke`] 翻译成自己的 paint。

use crate::geom::{Color, Point, Rect};

/// Fill + stroke style.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FillStrokeStyle {
    pub fill: Option<Fill>,
    pub stroke: Option<Stroke>,
}

impl FillStrokeStyle {
    /// Solid-fill style.
    #[must_use]
    pub fn fill(color: Color) -> Self {
        Self {
            fill: Some(Fill::Solid(color)),
            stroke: None,
        }
    }

    /// Linear-gradient fill style.
    #[must_use]
    pub fn fill_gradient(gradient: impl Into<Fill>) -> Self {
        Self {
            fill: Some(gradient.into()),
            stroke: None,
        }
    }

    /// Pure-stroke style.
    #[must_use]
    pub fn stroke(color: Color, width: f64) -> Self {
        Self {
            fill: None,
            stroke: Some(Stroke {
                color,
                width,
                ..Default::default()
            }),
        }
    }
}

/// An image used as a **paint**: the bitmap tiles across the shape on the grid given by `tile`.
///
/// Both backends express this natively and identically — SVG emits a `<pattern>`, the raster
/// backend an image brush in `Repeat` mode — so a filled shape looks the same in both.
///
/// Images are exempt from [`ColorMatrix`], exactly like [`Element::Image`]: they are pixels, not
/// paint colours.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageFill {
    /// The bitmap to paint.
    pub image: crate::render::Pixmap,
    /// One tile's **user-space** box: the bitmap is mapped onto it and repeated on that grid. The
    /// box's top-left anchors the grid.
    pub tile: Rect,
}

impl ImageFill {
    /// An image tiled on a grid of `tile`-sized cells (user space).
    #[must_use]
    pub fn new(image: crate::render::Pixmap, tile: Rect) -> Self {
        Self { image, tile }
    }

    /// Convenience: tile the image at its **natural pixel size**, with the first tile's top-left
    /// at `at`.
    #[must_use]
    pub fn natural(image: crate::render::Pixmap, at: Point) -> Self {
        let (w, h) = (image.width() as f64, image.height() as f64);
        Self {
            image,
            tile: Rect::new(at.x, at.y, at.x + w, at.y + h),
        }
    }
}

/// Fill definition.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    Solid(Color),
    LinearGradient(LinearGradient),
    RadialGradient(RadialGradient),
    /// Sweep (conic) gradient — see [`SweepGradient`].
    ///
    /// Exact on the raster backend (`peniko::GradientKind::Sweep`). Strokes cannot carry a
    /// gradient at all in this IR, so a fill is the only place a sweep appears.
    SweepGradient(SweepGradient),
    /// A tiled image paint — see [`ImageFill`].
    Image(ImageFill),
    /// Hand-drawn ("sketch") fill: a *style hint*, not literal geometry.
    ///
    /// The IR only records "this shape wants a hand-drawn fill"; each backend decides how to
    /// express it:
    /// - SVG: `<pattern>` (a tiny seamless tile + `patternAffine`), so the output stays small;
    /// - raster (vello): explicit hachure strokes / dots, clipped to the shape.
    ///
    /// Nothing produces this variant unless `sketch` is enabled — a scene built
    /// normally never contains it, so default rendering is bit-for-bit unchanged.
    Sketch(SketchFill),
}

/// Hand-drawn fill style (rough.js semantics: the fill is *drawn*, not painted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SketchFillStyle {
    /// Parallel hachure lines (the rough.js default).
    #[default]
    Hachure,
    /// Two crossing hachure families (90° apart).
    CrossHatch,
    /// Zig-zag hachure.
    Zigzag,
    /// Dot grid.
    Dots,
}

/// Parameters of a [`Fill::Sketch`] fill.
///
/// `angle` / `gap` / `fill_weight` mirror rough.js' `hachureAngle` / `hachureGap` /
/// `fillWeight`; both backends read the same numbers, so the two outputs agree on line
/// direction, spacing and weight (they differ only in the rasterizer's anti-aliasing).
#[derive(Debug, Clone, PartialEq)]
pub struct SketchFill {
    /// Colour of the drawn lines / dots (rough.js draws the fill in the fill colour).
    pub color: Color,
    /// Fill style.
    pub style: SketchFillStyle,
    /// Hachure direction in **degrees**. Default `-41.0` (rough.js' `hachureAngle`).
    pub angle: f64,
    /// Spacing between two hachure lines, in scene units. Default `4.0`.
    pub gap: f64,
    /// Stroke width of a single hachure line. Default `0.5`.
    pub fill_weight: f64,
}

impl SketchFill {
    /// A hachure fill in `color`, with rough.js' default angle / gap / weight.
    #[must_use]
    pub fn new(color: Color) -> Self {
        Self {
            color,
            style: SketchFillStyle::Hachure,
            angle: -41.0,
            gap: 4.0,
            fill_weight: 0.5,
        }
    }

    /// Set the fill style.
    #[must_use]
    pub fn with_style(mut self, style: SketchFillStyle) -> Self {
        self.style = style;
        self
    }

    /// Set the hachure direction (degrees).
    #[must_use]
    pub fn with_angle(mut self, angle: f64) -> Self {
        self.angle = angle;
        self
    }

    /// Set the spacing between hachure lines.
    #[must_use]
    pub fn with_gap(mut self, gap: f64) -> Self {
        self.gap = gap;
        self
    }

    /// Set the weight (stroke width) of a hachure line.
    #[must_use]
    pub fn with_fill_weight(mut self, weight: f64) -> Self {
        self.fill_weight = weight;
        self
    }

    /// Effective gap, guarded against degenerate values (`0` / negative / NaN would make the
    /// line count explode or the tile degenerate).
    #[must_use]
    pub fn gap(&self) -> f64 {
        if self.gap.is_finite() && self.gap > 0.05 {
            self.gap
        } else {
            4.0
        }
    }

    /// Effective weight, guarded against non-positive / non-finite values.
    #[must_use]
    pub fn weight(&self) -> f64 {
        if self.fill_weight.is_finite() && self.fill_weight > 0.0 {
            self.fill_weight.min(self.gap() * 0.5)
        } else {
            0.5
        }
    }
}

impl From<Color> for Fill {
    fn from(c: Color) -> Self {
        Self::Solid(c)
    }
}

impl From<LinearGradient> for Fill {
    fn from(g: LinearGradient) -> Self {
        Self::LinearGradient(g)
    }
}

impl From<RadialGradient> for Fill {
    fn from(g: RadialGradient) -> Self {
        Self::RadialGradient(g)
    }
}

impl From<SweepGradient> for Fill {
    fn from(g: SweepGradient) -> Self {
        Self::SweepGradient(g)
    }
}

impl From<ImageFill> for Fill {
    fn from(g: ImageFill) -> Self {
        Self::Image(g)
    }
}

/// How a gradient behaves **outside** its base range (SVG `spreadMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GradientSpread {
    /// Clamp to the end colours (SVG `pad`; the default).
    #[default]
    Pad,
    /// Repeat the ramp (SVG `repeat`).
    Repeat,
    /// Mirror the ramp (SVG `reflect`).
    Reflect,
}

/// Linear gradient (shared by `GradientPath` and `Fill::LinearGradient`).
#[derive(Debug, Clone, PartialEq)]
pub struct LinearGradient {
    pub start: Point,
    pub end: Point,
    pub stops: Vec<GradientStop>,
    /// Behaviour outside `start..end`; default [`GradientSpread::Pad`].
    pub spread: GradientSpread,
}

impl LinearGradient {
    /// Gradient from `start` to `end` (`spread = Pad`).
    #[must_use]
    pub fn new(start: Point, end: Point, stops: Vec<GradientStop>) -> Self {
        Self {
            start,
            end,
            stops,
            spread: GradientSpread::Pad,
        }
    }

    /// Set the spread mode (behaviour outside `start..end`).
    #[must_use]
    pub fn with_spread(mut self, spread: GradientSpread) -> Self {
        self.spread = spread;
        self
    }
}

/// Radial gradient: spreads outward from `center` with `radius` as the outer circle radius.
#[derive(Debug, Clone, PartialEq)]
pub struct RadialGradient {
    pub center: Point,
    pub radius: f64,
    pub stops: Vec<GradientStop>,
    /// Behaviour outside `0..radius`; default [`GradientSpread::Pad`].
    pub spread: GradientSpread,
}

impl RadialGradient {
    /// Gradient centred on `center` with `radius` (`spread = Pad`).
    #[must_use]
    pub fn new(center: Point, radius: f64, stops: Vec<GradientStop>) -> Self {
        Self {
            center,
            radius,
            stops,
            spread: GradientSpread::Pad,
        }
    }

    /// Set the spread mode (behaviour outside `0..radius`).
    #[must_use]
    pub fn with_spread(mut self, spread: GradientSpread) -> Self {
        self.spread = spread;
        self
    }
}

/// Sweep (conic) gradient: the **angle** around `center` drives the ramp — the natural fit for
/// gauges, progress rings and pie sectors.
///
/// Angles are radians in the scene's y-down system, measured from the +x axis and increasing
/// **clockwise** (the same convention as [`Element::Arc`] / [`Element::Pie`]). `start_angle` maps
/// to ramp offset 0 and `end_angle` to offset 1, so a partial range expresses a progress arc; use
/// [`SweepGradient::full`] for a whole turn.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepGradient {
    pub center: Point,
    /// Angle (radians) mapped to ramp offset 0.
    pub start_angle: f64,
    /// Angle (radians) mapped to ramp offset 1.
    pub end_angle: f64,
    pub stops: Vec<GradientStop>,
    /// Behaviour outside `start_angle..end_angle`; default [`GradientSpread::Pad`].
    pub spread: GradientSpread,
}

impl SweepGradient {
    /// Sweep from `start_angle` to `end_angle` (`spread = Pad`).
    #[must_use]
    pub fn new(center: Point, start_angle: f64, end_angle: f64, stops: Vec<GradientStop>) -> Self {
        Self {
            center,
            start_angle,
            end_angle,
            stops,
            spread: GradientSpread::Pad,
        }
    }

    /// A whole turn starting at `start_angle` (i.e. `start_angle .. start_angle + 2π`).
    #[must_use]
    pub fn full(center: Point, start_angle: f64, stops: Vec<GradientStop>) -> Self {
        Self::new(center, start_angle, start_angle + std::f64::consts::TAU, stops)
    }

    /// Set the spread mode (behaviour outside `start_angle..end_angle`).
    #[must_use]
    pub fn with_spread(mut self, spread: GradientSpread) -> Self {
        self.spread = spread;
        self
    }

    /// Ramp position (`0..1`, or outside it for non-[`Pad`](GradientSpread::Pad) spreads) that
    /// `angle` maps to.
    #[must_use]
    pub fn ramp_t(&self, angle: f64) -> f64 {
        let span = self.end_angle - self.start_angle;
        if span.abs() < 1e-12 {
            return 0.0;
        }
        let raw = (angle - self.start_angle) / span;
        match self.spread {
            GradientSpread::Pad => raw.clamp(0.0, 1.0),
            GradientSpread::Repeat => raw.rem_euclid(1.0),
            GradientSpread::Reflect => {
                let m = raw.rem_euclid(2.0);
                if m > 1.0 { 2.0 - m } else { m }
            }
        }
    }

    /// Colour at `angle` (radians, scene convention), interpolating the stops.
    #[must_use]
    pub fn sample(&self, angle: f64) -> Color {
        sample_stops(&self.stops, self.ramp_t(angle))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GradientStop {
    pub offset: f64,
    pub color: Color,
}

/// Sample a sorted stop ramp at `t`: clamp to the end colours outside the ramp, otherwise
/// linearly interpolate between the two surrounding stops.
///
/// Interpolation is straight (non-premultiplied) RGBA, matching how the backends blend adjacent
/// stops of a native gradient.
#[must_use]
pub fn sample_stops(stops: &[GradientStop], t: f64) -> Color {
    let Some(first) = stops.first() else {
        return Color::default();
    };
    if t <= first.offset {
        return first.color;
    }
    for w in stops.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if t >= a.offset && t <= b.offset {
            let span = b.offset - a.offset;
            let u = if span > 1e-12 { (t - a.offset) / span } else { 1.0 };
            return lerp_color(a.color, b.color, u);
        }
    }
    stops.last().map_or(first.color, |s| s.color)
}

/// Corner radii of a rounded rectangle: **one value, or one per corner**.
///
/// `From<f64>` keeps the uniform case ergonomic — `Element::rounded_rect(rect, 3.0, style)` still
/// works — while [`CornerRadii::new`] unlocks "one square corner" shapes (tooltips, chat bubbles,
/// tabs) that a single radius cannot express.
///
/// Each radius is clamped by kurbo to half the shorter side, so an oversized value degrades
/// gracefully instead of producing a self-intersecting outline.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CornerRadii {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

impl CornerRadii {
    /// The same radius on all four corners.
    #[must_use]
    pub const fn uniform(radius: f64) -> Self {
        Self {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: radius,
        }
    }

    /// Per-corner radii, clockwise from the top-left (matching SVG `border-radius` order).
    #[must_use]
    pub const fn new(top_left: f64, top_right: f64, bottom_right: f64, bottom_left: f64) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// Whether all four corners share one radius.
    #[must_use]
    pub fn is_uniform(&self) -> bool {
        self.top_left == self.top_right && self.top_right == self.bottom_right && self.bottom_right == self.bottom_left
    }

    /// The shared radius (meaningful when [`CornerRadii::is_uniform`]); otherwise the top-left one.
    #[must_use]
    pub fn uniform_value(&self) -> f64 {
        self.top_left
    }

    /// The kurbo representation.
    #[must_use]
    pub fn to_kurbo(self) -> kurbo::RoundedRectRadii {
        kurbo::RoundedRectRadii::new(self.top_left, self.top_right, self.bottom_right, self.bottom_left)
    }
}

impl From<f64> for CornerRadii {
    fn from(radius: f64) -> Self {
        Self::uniform(radius)
    }
}

/// Straight (non-premultiplied) RGBA interpolation, rounded to the nearest byte.
fn lerp_color(a: Color, b: Color, t: f64) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| {
        let v = f64::from(x) + (f64::from(y) - f64::from(x)) * t;
        v.round().clamp(0.0, 255.0) as u8
    };
    Color::rgba(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b), ch(a.a, b.a))
}

/// A 4×5 colour matrix: CSS `filter: grayscale()/saturate()/hue-rotate()` /
/// SVG `feColorMatrix type="matrix"` / Skia `ColorMatrix`.
///
/// Row-major, applied to **straight (non-premultiplied)** RGBA with channels in `0..1`; the fifth
/// column is the constant term (so `0.1` means `+25.5/255`):
///
/// ```text
/// r' = m0·r + m1·g + m2·b + m3·a + m4
/// g' = m5·r + m6·g + m7·b + m8·a + m9
/// b' = …
/// a' = …
/// ```
///
/// ## How the backends apply it
///
/// There is no colour-matrix primitive in `vello_cpu` / `peniko`, and vello does not expose a
/// subtree's offscreen bitmap, so a faithful offscreen post-process is not available on the raster
/// side. render therefore **bakes the matrix into every paint colour** it emits (solid fills /
/// strokes / text and every gradient stop) — on **both** backends, so the two agree pixel for
/// pixel, and it costs nothing at render time.
///
/// Two documented consequences of "bake into paints" rather than "post-process":
/// - **Images are not affected** (their pixels are a resource, not a paint colour);
/// - **Scope machinery is not affected** either — the scene background, a mask's paint, a clip, a
///   `blend_mode` and a `Filter`'s own drop-shadow colour are not content.
///
/// For the theming use cases (`grayscale`, `saturate`, `hue_rotate`, `tint`) this is exact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorMatrix(pub [f64; 20]);

impl ColorMatrix {
    /// The identity matrix (does nothing).
    pub const IDENTITY: Self = Self([
        1.0, 0.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 0.0, 1.0, 0.0,
    ]);

    /// From four rows of five coefficients (row-major).
    #[must_use]
    pub fn from_rows(rows: [[f64; 5]; 4]) -> Self {
        let mut m = [0.0; 20];
        for (i, row) in rows.iter().enumerate() {
            m[i * 5..i * 5 + 5].copy_from_slice(row);
        }
        Self(m)
    }

    /// The raw row-major coefficients.
    #[must_use]
    pub fn values(&self) -> &[f64; 20] {
        &self.0
    }

    /// Whether this matrix leaves every colour untouched.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Compose: apply `self` first, then `next` (i.e. `next ∘ self`).
    ///
    /// Used to accumulate a matrix down the tree: a child's matrix is applied to the raw paint
    /// colours, then its ancestors'.
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        let (a, b) = (&self.0, &next.0);
        let mut out = [0.0f64; 20];
        for row in 0..4 {
            for col in 0..5 {
                let mut v = 0.0;
                for k in 0..4 {
                    v += b[row * 5 + k] * a[k * 5 + col];
                }
                if col == 4 {
                    v += b[row * 5 + 4];
                }
                out[row * 5 + col] = v;
            }
        }
        Self(out)
    }

    /// Affine one colour (channels clamped back into `0..=255`, rounded).
    #[must_use]
    pub fn apply(&self, c: Color) -> Color {
        if self.is_identity() {
            return c;
        }
        let m = &self.0;
        let (r, g, b, a) = (
            f64::from(c.r) / 255.0,
            f64::from(c.g) / 255.0,
            f64::from(c.b) / 255.0,
            f64::from(c.a) / 255.0,
        );
        let ch = |row: usize| -> u8 {
            let o = row * 5;
            let v = m[o] * r + m[o + 1] * g + m[o + 2] * b + m[o + 3] * a + m[o + 4];
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        };
        Color::rgba(ch(0), ch(1), ch(2), ch(3))
    }

    /// Luminance-preserving desaturation — CSS `filter: grayscale(1)`, SVG `type="saturate"
    /// values="0"`.
    #[must_use]
    pub fn grayscale() -> Self {
        Self::saturate(0.0)
    }

    /// SVG `feColorMatrix type="saturate"`: `1.0` = unchanged, `0.0` = grayscale, `> 1` = more
    /// saturated.
    #[must_use]
    pub fn saturate(amount: f64) -> Self {
        let s = amount;
        let (lr, lg, lb) = (0.213, 0.715, 0.072);
        let k = 1.0 - s;
        Self::from_rows([
            [lr * k + s, lg * k, lb * k, 0.0, 0.0],
            [lr * k, lg * k + s, lb * k, 0.0, 0.0],
            [lr * k, lg * k, lb * k + s, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ])
    }

    /// CSS `filter: hue-rotate(<deg>)` (the angle is in degrees).
    #[must_use]
    pub fn hue_rotate(deg: f64) -> Self {
        // `sin_cos` returns `(sin, cos)`.
        let (s, c) = deg.to_radians().sin_cos();
        Self::from_rows([
            [
                0.213 + c * 0.787 - s * 0.213,
                0.715 - c * 0.715 - s * 0.715,
                0.072 - c * 0.072 + s * 0.928,
                0.0,
                0.0,
            ],
            [
                0.213 - c * 0.213 + s * 0.143,
                0.715 + c * 0.285 + s * 0.140,
                0.072 - c * 0.072 - s * 0.283,
                0.0,
                0.0,
            ],
            [
                0.213 - c * 0.213 - s * 0.787,
                0.715 - c * 0.715 + s * 0.715,
                0.072 + c * 0.928 + s * 0.072,
                0.0,
                0.0,
            ],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ])
    }

    /// `brightness(factor)`: scale the colour channels (`1.0` = unchanged).
    #[must_use]
    pub fn brightness(factor: f64) -> Self {
        Self::from_rows([
            [factor, 0.0, 0.0, 0.0, 0.0],
            [0.0, factor, 0.0, 0.0, 0.0],
            [0.0, 0.0, factor, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ])
    }

    /// `contrast(factor)`: scale about mid-grey (`1.0` = unchanged).
    #[must_use]
    pub fn contrast(factor: f64) -> Self {
        let t = (1.0 - factor) * 0.5;
        Self::from_rows([
            [factor, 0.0, 0.0, 0.0, t],
            [0.0, factor, 0.0, 0.0, t],
            [0.0, 0.0, factor, 0.0, t],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ])
    }

    /// Blend every colour toward `color` by `amount` (`0..1`) — the usual "theme tint" helper.
    #[must_use]
    pub fn tint(color: Color, amount: f64) -> Self {
        let a = amount.clamp(0.0, 1.0);
        let keep = 1.0 - a;
        let (tr, tg, tb) = (
            f64::from(color.r) / 255.0,
            f64::from(color.g) / 255.0,
            f64::from(color.b) / 255.0,
        );
        Self::from_rows([
            [keep, 0.0, 0.0, 0.0, tr * a],
            [0.0, keep, 0.0, 0.0, tg * a],
            [0.0, 0.0, keep, 0.0, tb * a],
            [0.0, 0.0, 0.0, 1.0, 0.0],
        ])
    }
}

/// Stroke definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
    /// Line cap: butt / round / square.
    pub line_cap: LineCap,
    /// Line join: miter / round / bevel.
    pub line_join: LineJoin,
    /// Dash array (alternating on/off lengths, same unit as `width`). Empty means solid.
    pub dash_array: Vec<f64>,
    /// Dash start offset.
    pub dash_offset: f64,
    /// Miter-join limit. Default 10.0, aligned with SVG / kurbo.
    pub miter_limit: f64,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            color: Color::default(),
            width: 0.0,
            line_cap: LineCap::default(),
            line_join: LineJoin::default(),
            dash_array: Vec::new(),
            dash_offset: 0.0,
            miter_limit: 10.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

impl Stroke {
    /// Convenience constructor: solid-color stroke.
    #[must_use]
    pub fn new(color: Color, width: f64) -> Self {
        Self {
            color,
            width,
            ..Default::default()
        }
    }

    /// Convenience constructor: dashed stroke (`dash_array` is the alternating on/off lengths).
    #[must_use]
    pub fn dashed(color: Color, width: f64, dash_array: Vec<f64>) -> Self {
        Self {
            color,
            width,
            dash_array,
            ..Default::default()
        }
    }

    /// The kurbo stroke style (caps / join / miter limit / dashes; `color` has no equivalent and
    /// is dropped).
    ///
    /// Shared by the raster backend and by the stroke-to-path conversion
    /// (`PathOps::outline`), so "what the stroked shape looks like" has exactly one
    /// definition.
    #[must_use]
    pub fn to_kurbo(&self) -> kurbo::Stroke {
        let cap = match self.line_cap {
            LineCap::Butt => kurbo::Cap::Butt,
            LineCap::Round => kurbo::Cap::Round,
            LineCap::Square => kurbo::Cap::Square,
        };
        let join = match self.line_join {
            LineJoin::Miter => kurbo::Join::Miter,
            LineJoin::Round => kurbo::Join::Round,
            LineJoin::Bevel => kurbo::Join::Bevel,
        };
        let mut k = kurbo::Stroke::new(self.width)
            .with_join(join)
            .with_caps(cap)
            .with_miter_limit(self.miter_limit);
        // An empty dash array means "solid" — leave kurbo's own default (no dashes) in place.
        if !self.dash_array.is_empty() {
            k.dash_pattern = self.dash_array.iter().copied().collect();
            k.dash_offset = self.dash_offset;
        }
        k
    }
}

/// Layer blend mode when compositing a scope onto its backdrop.
///
/// Mirrors CSS `mix-blend-mode` (W3C Compositing and Blending Level 1). Backends map it to
/// `peniko::Mix` (vello) or the `mix-blend-mode` style property (SVG). `Normal` (the default)
/// performs no blending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    /// No blending: the source replaces the backdrop (per its own alpha).
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    // ---- Porter-Duff compositing ops (no CSS `mix-blend-mode` equivalent; raster-only) ----
    /// Clear the destination (transparent where the scope covers).
    Clear,
    /// Replace the destination with the source (Porter-Duff *Src*).
    Copy,
    /// Keep only the destination.
    Dest,
    /// Destination placed over the source.
    DestOver,
    /// Source ∩ destination.
    SrcIn,
    /// Destination ∩ source.
    DestIn,
    /// Source outside the destination.
    SrcOut,
    /// Destination outside the source.
    DestOut,
    /// Source over the destination, both clipped to the source.
    SrcAtop,
    /// Destination over the source, both clipped to the destination.
    DestAtop,
    /// The non-overlapping regions of source and destination.
    Xor,
    /// Additive: source + destination (clamped).
    Plus,
    /// Additive with a lighter weight (`Plus`, non-premultiplied sum).
    PlusLighter,
}

impl BlendMode {
    /// Whether this is [`BlendMode::Normal`] (no blending).
    #[must_use]
    pub fn is_normal(self) -> bool {
        matches!(self, BlendMode::Normal)
    }

    /// The CSS `mix-blend-mode` keyword, or `None` for [`BlendMode::Normal`] (which emits no
    /// blending and can be skipped entirely).
    #[must_use]
    pub fn css_keyword(self) -> Option<&'static str> {
        Some(match self {
            BlendMode::Normal => return None,
            BlendMode::Multiply => "multiply",
            BlendMode::Screen => "screen",
            BlendMode::Overlay => "overlay",
            BlendMode::Darken => "darken",
            BlendMode::Lighten => "lighten",
            BlendMode::ColorDodge => "color-dodge",
            BlendMode::ColorBurn => "color-burn",
            BlendMode::HardLight => "hard-light",
            BlendMode::SoftLight => "soft-light",
            BlendMode::Difference => "difference",
            BlendMode::Exclusion => "exclusion",
            BlendMode::Hue => "hue",
            BlendMode::Saturation => "saturation",
            BlendMode::Color => "color",
            BlendMode::Luminosity => "luminosity",
            // Porter-Duff ops (`Clear` … `PlusLighter`) have no `mix-blend-mode` equivalent.
            _ => return None,
        })
    }

    /// Whether this is a **Porter-Duff compositing op** (`Clear` … `PlusLighter`) rather than a
    /// CSS `mix-blend-mode`.
    ///
    /// Porter-Duff ops are **raster-only**: SVG (and the browser) expose no per-element equivalent,
    /// so the SVG backend degrades them to [`BlendMode::Normal`].
    #[must_use]
    pub fn is_porter_duff(self) -> bool {
        matches!(
            self,
            BlendMode::Clear
                | BlendMode::Copy
                | BlendMode::Dest
                | BlendMode::DestOver
                | BlendMode::SrcIn
                | BlendMode::DestIn
                | BlendMode::SrcOut
                | BlendMode::DestOut
                | BlendMode::SrcAtop
                | BlendMode::DestAtop
                | BlendMode::Xor
                | BlendMode::Plus
                | BlendMode::PlusLighter
        )
    }
}
