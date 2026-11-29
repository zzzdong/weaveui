//! 裁剪 / 遮罩 / 滤镜：节点级（作用于整棵子树）的三种合成作用域。
//!
//! 三者都是纯值声明，几何词汇统一复用 [`Clip`]（遮罩的形状就是一块 clip 区域），
//! 具体光栅化归后端：SVG 分别映射到 `<clipPath>` / `<mask mask-type="alpha">` /
//! filter effects，vello 侧对应 `push_clip_path` / `push_layer` / 离屏层。

use crate::geom::{Color, Point, Rect, Vec2};
use kurbo::BezPath;

use super::Fill;

/// A clip shape: restrict a node (and its whole subtree) to drawing inside the shape.
///
/// As a node-level attribute ([`crate::render::SceneNode::clip`]) it acts on the subtree; the
/// shape coordinates are local user coordinates, composed with the node `transform` (transform
/// first, then clip).
/// Reuses existing geometry / path types for cross-backend consistency:
/// - SVG: `<clipPath>` + `clip-path="url(#...)"`
/// - vello: `push_clip_path` / `pop_clip_path`
#[derive(Debug, Clone, PartialEq)]
pub enum Clip {
    /// Rectangular clip.
    Rect(Rect),
    /// Rounded-rectangle clip.
    RoundedRect { rect: Rect, radius: f64 },
    /// Circular clip.
    Circle { center: Point, radius: f64 },
    /// Elliptical clip (rotatable).
    Ellipse { center: Point, radii: Vec2, rotation: f64 },
    /// Arbitrary Bézier-path clip (supports multiple sub-paths, default nonzero fill rule).
    Path(BezPath),
}

impl Clip {
    #[must_use]
    pub fn rect(rect: Rect) -> Self {
        Self::Rect(rect)
    }

    #[must_use]
    pub fn rounded_rect(rect: Rect, radius: f64) -> Self {
        Self::RoundedRect { rect, radius }
    }

    #[must_use]
    pub fn circle(center: Point, radius: f64) -> Self {
        Self::Circle { center, radius }
    }

    #[must_use]
    pub fn ellipse(center: Point, radii: Vec2, rotation: f64) -> Self {
        Self::Ellipse {
            center,
            radii,
            rotation,
        }
    }

    #[must_use]
    pub fn path(path: BezPath) -> Self {
        Self::Path(path)
    }

    /// Convert to a kurbo Bézier path (for path-consuming backends such as vello).
    #[must_use]
    pub fn to_bezpath(&self) -> BezPath {
        use kurbo::Shape;
        match self {
            Clip::Rect(rect) => {
                let mut p = BezPath::new();
                p.move_to((rect.min_x(), rect.min_y()));
                p.line_to((rect.max_x(), rect.min_y()));
                p.line_to((rect.max_x(), rect.max_y()));
                p.line_to((rect.min_x(), rect.max_y()));
                p.close_path();
                p
            }
            Clip::RoundedRect { rect, radius } => {
                kurbo::RoundedRect::new(rect.min_x(), rect.min_y(), rect.max_x(), rect.max_y(), *radius).to_path(0.1)
            }
            Clip::Circle { center, radius } => kurbo::Circle::new((center.x, center.y), *radius).to_path(0.1),
            Clip::Ellipse {
                center,
                radii,
                rotation,
            } => kurbo::Ellipse::new((center.x, center.y), (radii.x, radii.y), *rotation).to_path(0.1),
            Clip::Path(path) => path.clone(),
        }
    }
}

/// An alpha mask applied to a node's subtree.
///
/// Unlike [`Clip`] (which clips each primitive at draw time), a mask multiplies the alpha of the
/// subtree's **composited result**, so non-binary content is supported: the mask value is the
/// paint's alpha where `shape` covers — a translucent solid gives a uniform partial mask, a
/// gradient gives a smooth fade.
///
/// Backends: vello builds a canvas-sized mask bitmap and uses `RenderContext::push_layer`; SVG
/// emits `<mask mask-type="alpha">` (`maskContentUnits="userSpaceOnUse"`) — the explicit
/// `mask-type` is required because SVG masks default to *luminance*, not alpha.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    /// Shape the mask paint fills (reuses the [`Clip`] geometry vocabulary).
    pub shape: Clip,
    /// Paint whose alpha becomes the mask value.
    pub fill: Fill,
}

impl Mask {
    /// Opaque mask covering `shape` (equal to a [`Clip`], but applied at composite time).
    #[must_use]
    pub fn new(shape: Clip) -> Self {
        Self {
            shape,
            fill: Fill::Solid(Color::WHITE),
        }
    }

    /// Set the mask paint: its alpha is the mask value (`impl Into<Fill>` accepts a [`Color`],
    /// [`crate::render::LinearGradient`] or [`crate::render::RadialGradient`]).
    #[must_use]
    pub fn with_fill(mut self, fill: impl Into<Fill>) -> Self {
        self.fill = fill.into();
        self
    }
}

/// A post-processing filter applied to a node's subtree.
///
/// The subtree is rendered into an offscreen layer, filtered, then composited — mirroring CSS
/// `filter` / SVG filter effects. Only effects supported by **both** backends are exposed (vello's
/// filter support is single-primitive and experimental; it also panics under multi-threaded
/// rendering, which render does not enable by default).
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// Gaussian blur; `std_dev` is the standard deviation σ in px (visible reach ≈ 3σ).
    Blur {
        /// Standard deviation of the Gaussian kernel (px).
        std_dev: f64,
    },
    /// Drop shadow (the source is composited on top of the shadow).
    DropShadow {
        /// Horizontal offset (px; positive = right).
        dx: f64,
        /// Vertical offset (px; positive = down).
        dy: f64,
        /// Blur standard deviation of the shadow (px).
        std_dev: f64,
        /// Shadow color (its alpha is the shadow opacity).
        color: Color,
    },
}

impl Filter {
    /// A Gaussian blur with standard deviation `std_dev` (px).
    #[must_use]
    pub fn blur(std_dev: f64) -> Self {
        Self::Blur { std_dev }
    }

    /// A drop shadow offset by `(dx, dy)`, blurred by `std_dev`, in `color`.
    #[must_use]
    pub fn drop_shadow(dx: f64, dy: f64, std_dev: f64, color: Color) -> Self {
        Self::DropShadow { dx, dy, std_dev, color }
    }
}
