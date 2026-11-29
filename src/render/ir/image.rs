//! 图像资源：已解码位图 + 适配方式 + 重采样质量。
//!
//! **渲染层不解码**——`pixmap` 一定是调用方/资源层给的 RGBA8 位图；
//! 这里只描述"怎么摆、怎么采样"。

use crate::render::Pixmap;

/// How an image fits inside its target frame (`NodeData::Image.frame`, pt/px coordinates).
///
/// Mirrors the `ObjectFit` concept used by downstream crates such as liepress, but is a
/// self-contained enum in the render IR so the rendering layer does not depend on a
/// document layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ObjectFit {
    /// Scale to fit while preserving aspect ratio, fully visible (may pad inside the frame).
    /// Corresponds to SVG `meet`.
    #[default]
    Contain,
    /// Scale to fill while preserving aspect ratio, cropping the overflow. Corresponds to SVG `slice`.
    Cover,
    /// Stretch to fill the frame (may distort).
    Fill,
    /// No scaling; place at the frame's top-left at original pixel size (may overflow or pad).
    None,
    /// **Repeat** the image at its original pixel size across the frame (clipped to it) — the
    /// tiling/pattern fill. The raster backend wraps while blitting; SVG emits a `<pattern>`.
    Tile,
}

/// How an image is resampled when its pixel grid does not match the size it is drawn at.
///
/// The raster backend implements all three itself. The SVG backend can only pass a hint to the
/// browser (`image-rendering`), so there the exact look is the browser's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageQuality {
    /// Nearest neighbour: fast and blocky — exactly right for pixel art / QR-like images.
    Nearest,
    /// Bilinear (triangle filter); the default. Smooth and cheap.
    #[default]
    Bilinear,
    /// Bicubic (Catmull-Rom, a = -0.5): sharper edges when enlarging. When *shrinking* the kernel
    /// widens into a prefilter, so it also avoids the aliasing a plain bilinear downscale shows.
    Bicubic,
}

/// Image resource inside a scene (self-contained RGBA8 bitmap).
///
/// Holds an already-decoded pixel bitmap ([`Pixmap`]); **render does not decode** —
/// decoding is the caller's / resource-loading layer's responsibility. `frame` (given in
/// [`crate::render::Element::Image`]) is the display area; `object_fit` decides how the image maps
/// onto `frame`.
#[derive(Debug, Clone)]
pub struct SceneImage {
    /// Decoded RGBA8 bitmap.
    pub pixmap: Pixmap,
    /// Fit mode.
    pub object_fit: ObjectFit,
    /// Resampling quality when the bitmap is scaled.
    pub quality: ImageQuality,
}

impl SceneImage {
    /// Construct from an already-decoded RGBA8 bitmap (default `object_fit = Contain`).
    #[must_use]
    pub fn from_pixmap(pixmap: Pixmap) -> Self {
        Self {
            pixmap,
            object_fit: ObjectFit::Contain,
            quality: ImageQuality::default(),
        }
    }

    /// Convenience: build a bitmap from RGBA8 pixels (default `object_fit = Contain`).
    ///
    /// The length must be `4 * width * height`, otherwise `None` is returned.
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, pixels: impl Into<std::sync::Arc<[u8]>>) -> Option<Self> {
        Pixmap::from_rgba8(width, height, pixels).map(Self::from_pixmap)
    }

    /// Convenience: decode from PNG bytes (`png` is a permanent dependency). Returns `None`
    /// for non-PNG input or decode failure.
    #[must_use]
    pub fn from_png(bytes: &[u8]) -> Option<Self> {
        Pixmap::decode_png(bytes).map(Self::from_pixmap)
    }

    /// Original pixel width.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    /// Original pixel height.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// Set the fit mode.
    #[must_use]
    pub fn with_object_fit(mut self, fit: ObjectFit) -> Self {
        self.object_fit = fit;
        self
    }

    /// Set the resampling quality used when the bitmap is scaled.
    #[must_use]
    pub fn with_quality(mut self, quality: ImageQuality) -> Self {
        self.quality = quality;
        self
    }

    /// The `preserveAspectRatio` fragment (without prefix) used for SVG output.
    ///
    /// `None` together with `"none"` plus the raw pixel width/height on the SVG side
    /// achieves "no scaling, top-left".
    #[must_use]
    pub fn preserve_aspect_ratio(&self) -> &'static str {
        match self.object_fit {
            ObjectFit::Contain => "xMidYMid meet",
            ObjectFit::Cover => "xMidYMid slice",
            ObjectFit::Fill => "none",
            // `Tile` is emitted as a `<pattern>` instead, so this value is never used for it.
            ObjectFit::None | ObjectFit::Tile => "none",
        }
    }
}
