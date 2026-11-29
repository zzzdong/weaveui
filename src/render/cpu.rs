//! Rasterization backend based on `vello_cpu`.
//!
//! Renders a [`Scene`] into a [`crate::render::Pixmap`] (self-contained, non-premultiplied RGBA8),
//! which can be further exported to PNG. Internally it rasterizes through `vello_cpu` and
//! converts the result to render's own bitmap type, so downstream code never needs to
//! depend on `vello_cpu` directly.
//! Text prefers the caller-provided [`crate::text::TextLayout`]; if absent, it is laid out on the fly
//! via [`crate::text::measure_text`].
//!
//! Notes:
//! - Filling uniformly goes through `paint_path`, supporting
//!   `Solid` / linear / radial / **sweep (conic)** gradient (native `peniko` `Sweep`, exact);
//!   strokes support dashes (`dash_pattern`) and `miter_limit`.
//! - Affines are maintained with an independent stack (`push_transform` composes with the
//!   parent transform, `pop_transform` restores it), supporting nested Groups.
//! - Node / layer opacity is applied as an **isolated compositing layer** (`RenderContext::
//!   push_layer`), i.e. the alpha scales the *composited result* of the scope — matching the SVG
//!   backend's `<g opacity>` even when sub-shapes overlap.

use std::collections::HashMap;
use std::sync::Arc;

use kurbo::{BezPath, Circle, Point as VPoint, Rect as VRect, Shape, Stroke as KurboStroke};
use vello_cpu::peniko::color::AlphaColor;
use vello_cpu::{PixelMetadata, Pixmap as VelloPixmap, RenderContext, Resources};

use crate::geom::{Affine, Color, Point, Rect};
use crate::render::Pixmap;
use crate::render::Renderer;
use crate::render::{BlendMode, ColorMatrix, Fill, FillStrokeStyle, LinearGradient, Scene, SketchFill, Stroke};
use crate::text::TextStyle;

// 子模块只放"值 → vello"的纯换算与位图搬运；渲染状态仍然只在本文件。
mod convert;
mod image;

use convert::*;
use image::*;

/// vello_cpu rasterization renderer.
#[derive(Debug)]
pub struct VelloPixmapRenderer {
    ctx: RenderContext,
    resources: Resources,
    width: u32,
    height: u32,
    background: Option<Color>,
    /// Affine stack: top is the currently active composed transform.
    transform_stack: Vec<vello_cpu::kurbo::Affine>,
    /// Colour-matrix stack: the top (composed) matrix is baked into every paint colour.
    color_matrices: Vec<ColorMatrix>,
    /// Anti-aliasing stack: the top value is the active setting (`true` = anti-aliased).
    antialias_stack: Vec<bool>,
    /// 字体字节 → vello `FontData` 缓存。
    ///
    /// `TextRun::font_data` 是 `Arc<Vec<u8>>`（中文字体常见 10–20 MB）。此前每个 run、
    /// 每一帧都 `.clone()` 整份字节再造 `FontData`；这里按 `Arc` 指针缓存，并**同时持有
    /// 一份 `Arc` 克隆**，防止字节被释放后地址被复用造成错误命中。
    font_cache: HashMap<usize, (Arc<Vec<u8>>, vello_cpu::peniko::FontData)>,
}

/// Clamp a canvas dimension (in device pixels) into vello_cpu's `1..=u16::MAX` range.
///
/// `RenderContext` / `Pixmap` both take `u16`, so an unclamped `as u16` would silently
/// truncate (e.g. 70000 → 4464) and produce a wrong-sized canvas.
fn clamp_canvas(v: f64) -> u16 {
    if !v.is_finite() || v < 1.0 {
        1
    } else {
        v.round().min(u16::MAX as f64) as u16
    }
}

/// Clamp a bitmap dimension (in pixels) into `1..=u16::MAX`.
fn clamp_px(v: f64) -> u32 {
    if !v.is_finite() || v < 1.0 {
        1
    } else {
        (v.ceil() as u32).min(u16::MAX as u32)
    }
}

impl VelloPixmapRenderer {
    /// Create a renderer with the given output canvas size (in device pixels).
    ///
    /// Sizes above `u16::MAX` are clamped (vello_cpu's canvas limit).
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.min(u16::MAX as u32);
        let h = height.min(u16::MAX as u32);
        Self {
            ctx: RenderContext::new(w as u16, h as u16),
            resources: Resources::new(),
            width: w,
            height: h,
            background: None,
            transform_stack: Vec::new(),
            color_matrices: Vec::new(),
            antialias_stack: Vec::new(),
            font_cache: HashMap::new(),
        }
    }

    /// 改变输出画布尺寸（保留字体 / 字形缓存）。
    ///
    /// 连续帧复用同一个 renderer 时，窗口尺寸变化必须调这里，否则
    /// `render_scene_to_pixmap` 仍按构造时的尺寸输出。
    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.min(u16::MAX as u32);
        let h = height.min(u16::MAX as u32);
        if (w, h) == (self.width, self.height) {
            return;
        }
        self.ctx.reset_and_resize(w as u16, h as u16);
        self.width = w;
        self.height = h;
    }

    /// Explicit background color; when unset, [`Scene::background`] is used.
    ///
    /// A fully transparent color (`Color::TRANSPARENT`) keeps the canvas transparent
    /// (no background is painted).
    #[must_use]
    pub fn with_background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Render the scene and return a [`crate::render::Pixmap`] (non-premultiplied RGBA8).
    ///
    /// Reuses the same `RenderContext` / `Resources` (glyph, atlas caches persist across frames);
    /// `reset()` clears the previous frame's scene before each render, so the same renderer can
    /// render multiple frames repeatedly.
    ///
    /// The output canvas is exactly the size given at construction
    /// (["renderer size = output size"](crate::render::VelloPixmapRenderer::render_scene_to_pixmap)).
    /// The scene is mapped onto the logical viewport `输出尺寸 / scene.scale` with a uniform
    /// `meet` fit (scale plus centering), then that viewport is scaled up by `scene.scale` —
    /// i.e. `scale` is a pure *density* knob, never a silent enlargement of the canvas.
    pub fn render_scene_to_pixmap(&mut self, scene: &Scene) -> Pixmap {
        // Output canvas = the size given at construction (clamped to vello_cpu's u16 range).
        //
        // Deliberately **not** multiplied by `scene.scale`: downstream (e.g. liepress) builds the
        // scene at final pixel size and passes `scene.width` straight in while also recording
        // `scene.scale = dpi / 72` as metadata — applying it here would enlarge the canvas a
        // second time. Pixel density is the caller's choice via the constructor.
        let out_w = clamp_canvas(self.width as f64);
        let out_h = clamp_canvas(self.height as f64);
        // The viewport equals the canvas, so `meet` centres the scene exactly as before and the
        // region origin is zero — this path stays bit-identical to the pre-0.3.2 implementation.
        let viewport = (f64::from(out_w), f64::from(out_h));
        self.render_frame(scene, viewport, (0.0, 0.0), out_w, out_h)
    }

    /// Render only a rectangular region of the scene and return that region's bitmap.
    ///
    /// This is the incremental-rendering entry point: only pixels inside `region` are
    /// rasterized, so a caller that owns a persistent full-frame buffer can refresh a small
    /// damaged area instead of redrawing the whole window.
    ///
    /// * `viewport` — the **full** canvas size in device pixels. It is used only to compute the
    ///   `preserveAspectRatio="xMidYMid meet"` fit, exactly like
    ///   [`Self::render_scene_to_pixmap`]. Passing the region size here would *rescale* the
    ///   scene instead of cropping it.
    /// * `origin` — top-left corner of the region inside that full canvas, in device pixels.
    ///   Should be integer-aligned: a fractional origin shifts the scene by a subpixel amount
    ///   and shows up as anti-aliasing seams along the region border.
    /// * `width` / `height` — region size in device pixels (clamped to vello_cpu's `u16` range).
    ///
    /// The returned [`crate::render::Pixmap`] is `width × height`, non-premultiplied RGBA8 — the same
    /// format as [`Self::render_scene_to_pixmap`] — so callers can blit it at `origin` with a
    /// straight copy. The scene background is filled across the whole region, which makes an
    /// overwrite blit correct for opaque backgrounds.
    pub fn render_scene_region(
        &mut self,
        scene: &Scene,
        viewport: (f64, f64),
        origin: (f64, f64),
        width: u16,
        height: u16,
    ) -> Pixmap {
        let out_w = clamp_canvas(f64::from(width));
        let out_h = clamp_canvas(f64::from(height));
        self.render_frame(scene, viewport, origin, out_w, out_h)
    }

    /// Shared implementation of [`Self::render_scene_to_pixmap`] and
    /// [`Self::render_scene_region`].
    ///
    /// `out_w` / `out_h` are the canvas (= returned bitmap) size, `viewport` is the reference
    /// size the `meet` fit maps the scene onto, and `origin` is the device-pixel offset of this
    /// canvas inside the full frame (subtracted last, so it never influences scaling).
    fn render_frame(
        &mut self,
        scene: &Scene,
        viewport: (f64, f64),
        origin: (f64, f64),
        out_w: u16,
        out_h: u16,
    ) -> Pixmap {
        // Clear the previous frame's scene and state (including the transform stack, to avoid
        // residue after an abnormal interruption of the previous frame).
        if self.ctx.width() != out_w || self.ctx.height() != out_h {
            self.ctx.reset_and_resize(out_w, out_h);
        } else {
            self.ctx.reset();
        }
        self.transform_stack.clear();
        self.color_matrices.clear();
        self.antialias_stack.clear();
        // Restore the default (area anti-aliased) state explicitly: `ctx.reset()` is not
        // documented to reset the aliasing threshold, and a previous frame may have left it off.
        self.ctx.set_aliasing_threshold(None);

        // 整窗背景位图：像素尺寸与画布一致时按 1:1 预填充（一次预乘 + 拷贝），
        // 随后场景图元（状态栏 / 光标 / 浮层）直接叠在它上面。尺寸不一致时忽略，
        // 退回背景色，避免隐式缩放带来不可控成本。
        let prefill = scene
            .background_image
            .as_ref()
            .and_then(|image| background_prefill(image, origin, viewport, out_w, out_h));

        // Background: fall back to the scene's background (the Scene is the authoritative IR);
        // skip painting an alpha-0 background so a transparent canvas stays possible.
        let bg = self.background.unwrap_or(scene.background);
        if prefill.is_none() && bg.a > 0 {
            self.ctx.set_transform(vello_cpu::kurbo::Affine::IDENTITY);
            let rect = VRect::new(0.0, 0.0, out_w as f64, out_h as f64);
            // The scene background is not subtree content: never colour-filtered.
            self.ctx.set_paint(vello_color(&bg));
            self.ctx.fill_rect(&rect);
        }

        // Scene coordinates (scene.width × scene.height) must map to the pixel coordinates of
        // the **full viewport**, with `scene.scale` acting as the pixel density — the exact
        // contract of the SVG backend, where the output size is `width/height` and the drawing
        // coordinate system is `viewBox = 输出尺寸 / scale`:
        //
        //   1. scene → viewBox (viewport/scale), via `preserveAspectRatio="xMidYMid meet"`
        //      (uniform scale + centering; scaling by width alone would overflow / crop the
        //      vertical axis whenever the aspect ratios differ).
        //   2. viewBox → device pixels, uniformly by `scale`.
        //   3. device pixels → this canvas, by subtracting `origin` (a pure translate, so the
        //      fit above stays independent of the region size).
        let density = if scene.scale.is_finite() && scene.scale > 0.0 {
            scene.scale
        } else {
            1.0
        };
        let (vw, vh) = (viewport.0 / density, viewport.1 / density);
        let (s, tx, ty) = if scene.width > 0.0 && scene.height > 0.0 {
            let s = (vw / scene.width).min(vh / scene.height);
            (s, (vw - scene.width * s) / 2.0, (vh - scene.height * s) / 2.0)
        } else {
            (1.0, 0.0, 0.0)
        };
        let fit = vello_cpu::kurbo::Affine::new([s, 0.0, 0.0, s, tx, ty]);
        let base = vello_cpu::kurbo::Affine::translate((-origin.0, -origin.1))
            * vello_cpu::kurbo::Affine::scale(density)
            * fit;
        self.ctx.set_transform(base);
        self.transform_stack.push(base);
        // Delegate the default traversal (sorting + Group recursion + node attributes + local
        // transform).
        self.render_scene(scene);
        if self.transform_stack.pop().is_some() {
            self.ctx.set_transform(vello_cpu::kurbo::Affine::IDENTITY);
        }

        // 有背景位图时直接从预乘字节构造画布；否则建全透明画布。
        let has_prefill = prefill.is_some();
        let mut vello_pixmap = match prefill {
            Some(patch) => VelloPixmap::from_parts(
                patch,
                out_w,
                out_h,
                PixelMetadata::new(vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied, true),
            ),
            None => VelloPixmap::new(out_w, out_h),
        };
        let mut settings = vello_cpu::RasterizerSettings::default();
        if has_prefill {
            // 预填充的画布要保留：让场景以 src-over 叠上去，而不是清空后重画背景。
            settings.target_init = vello_cpu::TargetInit::SrcOver;
        }
        self.ctx.render_with(&mut vello_pixmap, &mut self.resources, settings);
        // vello 的 Pixmap 是**预乘** RGBA8；对外统一返回 render 自有的**非预乘** RGBA8
        // [`crate::render::Pixmap`]（与 PNG / SVG 内嵌及其它后端同语义），使下游无需依赖 vello_cpu。
        let data = pixmap_to_rgba8(&vello_pixmap);
        // 长度由 `pixmap_to_rgba8`（每像素恒 4 字节）与上方 `VelloPixmap::new(out_w, out_h)`
        // 构造保证，release 下不设 panic 路径：debug 断言不变式，异常时防御性回退透明底。
        let expected = u32::from(out_w) as usize * u32::from(out_h) as usize * 4;
        debug_assert_eq!(data.len(), expected, "渲染输出尺寸与像素缓冲区长度不一致");
        Pixmap::from_rgba8(u32::from(out_w), u32::from(out_h), data).unwrap_or_else(|| {
            Pixmap::from_rgba8(u32::from(out_w), u32::from(out_h), vec![0u8; expected])
                .expect("固定尺寸零缓冲区长度必然匹配")
        })
    }

    /// Render the scene and export PNG bytes (depends on the permanent `png` encoder).
    ///
    /// The PNG size equals the renderer's canvas size (see
    /// [`VelloPixmapRenderer::render_scene_to_pixmap`]); `scene.scale` is not applied.
    pub fn render_png(&mut self, scene: &Scene) -> Vec<u8> {
        self.render_scene_to_pixmap(scene).to_png()
    }

    /// Convert a render color to a vello color, with the **active colour matrix baked in**.
    ///
    /// Node / layer opacity is deliberately **not** baked into the color: it is applied as an
    /// isolated compositing layer (see [`Renderer::push_opacity`]) so a scope's sub-shapes
    /// composite before the alpha is scaled — matching the SVG backend's `<g opacity>`. A colour
    /// matrix *is* baked (the SVG backend does the same), so both agree pixel for pixel; see
    /// [`crate::render::ColorMatrix`].
    fn to_vello(&self, color: &Color) -> AlphaColor<vello_cpu::color::Srgb> {
        vello_color(&self.current_color_matrix().apply(*color))
    }

    /// The currently active scene (composed) transform: the top of the stack, or identity when
    /// no transform is applied.
    fn current_transform(&self) -> vello_cpu::kurbo::Affine {
        self.transform_stack
            .last()
            .copied()
            .unwrap_or(vello_cpu::kurbo::Affine::IDENTITY)
    }

    /// The colour matrix currently baked into paint colours (identity outside such a scope).
    fn current_color_matrix(&self) -> ColorMatrix {
        self.color_matrices.last().copied().unwrap_or(ColorMatrix::IDENTITY)
    }

    /// Set the current brush according to `Fill` (Solid / linear / radial gradient).
    ///
    /// [`Fill::Sketch`] is *not* painted here — a hand-drawn fill is pen strokes, not a brush;
    /// it goes through [`Self::paint_sketch_fill`]. This arm only exists so an accidental direct
    /// call degrades to the pen colour instead of doing nothing.
    fn set_fill(&mut self, fill: &Fill) {
        let scene_transform = self.current_transform();
        let matrix = self.current_color_matrix();
        apply_fill(&mut self.ctx, scene_transform, fill, matrix);
    }

    /// Rasterize a mask into a canvas-sized [`vello_cpu::Mask`] (device space).
    ///
    /// The mask shape/paint are drawn with the node's current transform, so the shape is in the
    /// node's local coordinates — the same space the masked content is drawn in. A new bitmap is
    /// built per masked node (masks are comparatively rare; caching is a possible optimisation).
    fn build_mask(&self, mask: &crate::render::Mask) -> vello_cpu::Mask {
        let (w, h) = (self.ctx.width(), self.ctx.height());
        let scene_transform = self.current_transform();
        let mut ctx = RenderContext::new(w, h);
        ctx.set_transform(scene_transform);
        // A mask's paint is *scope machinery*, not subtree content: never colour-filtered.
        apply_fill(&mut ctx, scene_transform, &mask.fill, ColorMatrix::IDENTITY);
        ctx.fill_path(&mask.shape.to_bezpath());
        let mut pm = VelloPixmap::new(w, h);
        let mut resources = Resources::new();
        ctx.render(&mut pm, &mut resources);
        vello_cpu::Mask::new_alpha(&pm)
    }

    /// Unified drawing: fill (any type) + optional stroke (including dashes).
    fn paint_path(&mut self, path: &BezPath, style: &FillStrokeStyle) {
        match &style.fill {
            Some(Fill::Sketch(sf)) => self.paint_sketch_fill(path, sf),
            Some(fill) => {
                self.set_fill(fill);
                self.ctx.fill_path(path);
                // A gradient fill set a user-space paint transform; reset it after drawing.
                self.ctx.reset_paint_transform();
            }
            None => {}
        }
        if let Some(s) = &style.stroke {
            self.ctx.set_paint(self.to_vello(&s.color));
            self.ctx.set_stroke(s.to_kurbo());
            self.ctx.stroke_path(path);
        }
    }

    /// Draw a hand-drawn fill: real pen strokes (or dots) clipped to the shape.
    ///
    /// vello has no `<pattern>` equivalent, so the fill is materialised — but the naive "one clip
    /// per stroke" would open hundreds of mask layers for a single shape. Everything belonging
    /// to one element is therefore batched into **one** path under a single clip push/pop.
    fn paint_sketch_fill(&mut self, path: &BezPath, sf: &SketchFill) {
        let bbox = path.bounding_box();
        if !bbox.is_finite() || bbox.width() <= 0.0 || bbox.height() <= 0.0 {
            return;
        }
        let cap = crate::render::sketch_fill::HARD_CAP;
        self.ctx.set_paint(self.to_vello(&sf.color));
        self.ctx.push_clip_path(path);
        if crate::render::sketch_fill::is_stroke_style(sf) {
            let mut strokes = BezPath::new();
            for line in crate::render::sketch_fill::strokes(bbox, sf, cap) {
                let mut it = line.iter();
                if let Some(p0) = it.next() {
                    strokes.move_to(VPoint::new(p0.x, p0.y));
                    for p in it {
                        strokes.line_to(VPoint::new(p.x, p.y));
                    }
                }
            }
            if !strokes.elements().is_empty() {
                self.ctx.set_stroke(KurboStroke {
                    width: sf.weight(),
                    join: kurbo::Join::Round,
                    start_cap: kurbo::Cap::Butt,
                    end_cap: kurbo::Cap::Butt,
                    ..Default::default()
                });
                self.ctx.stroke_path(&strokes);
            }
        } else {
            let (centers, r) = crate::render::sketch_fill::dots(bbox, sf, cap);
            if !centers.is_empty() {
                let mut dots = BezPath::new();
                for c in centers {
                    dots.extend(Circle::new(VPoint::new(c.x, c.y), r).to_path(0.3));
                }
                self.ctx.fill_path(&dots);
            }
        }
        self.ctx.pop_clip();
    }

    /// 取 run 对应的 vello 字体：按字体字节的 `Arc` 指针缓存，跨帧复用。
    fn font_data_for(&mut self, run: &crate::text::TextRun) -> vello_cpu::peniko::FontData {
        let key = Arc::as_ptr(&run.font_data) as usize;
        if let Some((_, data)) = self.font_cache.get(&key) {
            return data.clone();
        }
        // Blob 需要自有字节，这里只做一次；`Arc` 克隆留在缓存里把地址钉住。
        let data = vello_cpu::peniko::FontData::new(vello_cpu::peniko::Blob::from(run.font_data.as_ref().clone()), 0);
        self.font_cache.insert(key, (Arc::clone(&run.font_data), data.clone()));
        data
    }
}

impl Renderer for VelloPixmapRenderer {
    fn draw_rect(&mut self, rect: Rect, style: &FillStrokeStyle) {
        // 统一转路径绘制，以支持渐变填充与虚线描边。
        let mut path = BezPath::new();
        path.move_to((rect.min_x(), rect.min_y()));
        path.line_to((rect.max_x(), rect.min_y()));
        path.line_to((rect.max_x(), rect.max_y()));
        path.line_to((rect.min_x(), rect.max_y()));
        path.close_path();
        self.paint_path(&path, style);
    }

    fn draw_circle(&mut self, center: Point, radius: f64, style: &FillStrokeStyle) {
        let circle = Circle::new(VPoint::new(center.x, center.y), radius);
        let path = circle.to_path(0.1);
        self.paint_path(&path, style);
    }

    fn draw_line(&mut self, start: Point, end: Point, style: &Stroke) {
        let mut path = BezPath::new();
        path.move_to(VPoint::new(start.x, start.y));
        path.line_to(VPoint::new(end.x, end.y));
        self.ctx.set_paint(self.to_vello(&style.color));
        self.ctx.set_stroke(style.to_kurbo());
        self.ctx.stroke_path(&path);
    }

    fn draw_polyline(&mut self, points: &[Point], style: &Stroke) {
        if points.len() < 2 {
            return;
        }
        let mut path = BezPath::new();
        path.move_to(VPoint::new(points[0].x, points[0].y));
        for p in &points[1..] {
            path.line_to(VPoint::new(p.x, p.y));
        }
        self.ctx.set_paint(self.to_vello(&style.color));
        self.ctx.set_stroke(style.to_kurbo());
        self.ctx.stroke_path(&path);
    }

    fn draw_path(&mut self, path: &BezPath, style: &FillStrokeStyle, closed: bool) {
        let path = if closed {
            let mut p = path.clone();
            p.close_path();
            p
        } else {
            path.clone()
        };
        self.paint_path(&path, style);
    }

    fn draw_gradient_path(&mut self, path: &BezPath, gradient: &LinearGradient, stroke: Option<&Stroke>) {
        use vello_cpu::peniko::{GradientKind, LinearGradientPosition};
        let kind = GradientKind::Linear(LinearGradientPosition::new(
            VPoint::new(gradient.start.x, gradient.start.y),
            VPoint::new(gradient.end.x, gradient.end.y),
        ));
        let scene_transform = self.current_transform();
        let matrix = self.current_color_matrix();
        set_gradient_paint(
            &mut self.ctx,
            scene_transform,
            kind,
            &gradient.stops,
            gradient.spread,
            matrix,
        );
        self.ctx.fill_path(path);
        // 渐变 fill 设置了 user-space paint transform，绘制后复位。
        self.ctx.reset_paint_transform();

        if let Some(s) = stroke {
            self.ctx.set_paint(self.to_vello(&s.color));
            self.ctx.set_stroke(s.to_kurbo());
            self.ctx.stroke_path(path);
        }
    }

    fn draw_image(&mut self, image: &crate::render::SceneImage, frame: Rect, opacity: f64) {
        let src = &image.pixmap;
        if src.width() == 0 || src.height() == 0 {
            return;
        }
        // 图片自身的 opacity 单独作用于此位图；节点 / 图层的 opacity 由 `push_opacity`
        // 推入的隔离层负责（不再逐图元乘 alpha）。
        let op = opacity.clamp(0.0, 1.0);
        if op <= 0.0 {
            return;
        }

        // frame 已处于 px 坐标（场景坐标即 px）；直接换算到设备像素。
        let fx = frame.min_x();
        let fy = frame.min_y();
        let fw = frame.width().max(1.0);
        let fh = frame.height().max(1.0);

        // 按 object_fit 计算图片在 frame 内的实际绘制矩形（局部坐标，相对 frame 原点）。
        let iw = src.width() as f64;
        let ih = src.height() as f64;
        let (dw, dh, offx, offy) = match image.object_fit {
            crate::render::ObjectFit::Fill => (fw, fh, 0.0, 0.0),
            // A tile is drawn at its natural pixel size and repeated (see the blit below).
            crate::render::ObjectFit::None | crate::render::ObjectFit::Tile => (iw, ih, 0.0, 0.0),
            fit => {
                let scale = if fit == crate::render::ObjectFit::Cover {
                    (fw / iw).max(fh / ih)
                } else {
                    (fw / iw).min(fh / ih)
                };
                let dw = iw * scale;
                let dh = ih * scale;
                (dw, dh, (fw - dw) / 2.0, (fh - dh) / 2.0)
            }
        };

        // 画布之外的图片无需绘制：先做可见性剔除，省掉后续的大块位图分配与 blit。
        let t = self.current_transform();
        let (canvas_w, canvas_h) = (self.ctx.width() as f64, self.ctx.height() as f64);
        let corners = [
            t * VPoint::new(fx, fy),
            t * VPoint::new(fx + fw, fy),
            t * VPoint::new(fx, fy + fh),
            t * VPoint::new(fx + fw, fy + fh),
        ];
        let (min_x, max_x) = corners
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.x), b.max(p.x)));
        let (min_y, max_y) = corners
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.y), b.max(p.y)));
        if max_x <= 0.0 || min_x >= canvas_w || max_y <= 0.0 || min_y >= canvas_h {
            return;
        }

        // 中间位图的像素上限：frame / dest 以场景坐标给出，乘当前变换的实际缩放
        // （|det|^0.5）折算到设备像素。极端 frame（如 65535×65535）或"极小图 + Cover"
        // 会放大出 GB 级位图，这里统一按 1/k 降采样（k=1 时行为完全不变）。
        let mag = t.determinant().abs().sqrt().max(1e-6);
        let cap = (canvas_w * canvas_h * 4.0).clamp(16.0 * 1024.0 * 1024.0, 64.0 * 1024.0 * 1024.0);
        let area = (dw * dh).max(fw * fh) * mag * mag;
        let k = if area > cap {
            (area / cap).sqrt().ceil().max(1.0)
        } else {
            1.0
        };

        // 目标帧位图（frame 大小，透明底）；cover/none 时图片可能溢出 frame，
        // 用 fill_rect 的裁剪范围（frame）裁掉溢出部分，省去显式 clip。
        let frame_w = clamp_px(fw / k);
        let frame_h = clamp_px(fh / k);
        let dest_w = clamp_px(dw / k);
        let dest_h = clamp_px(dh / k);
        // 缩放源位图（RGBA8）到目标尺寸。
        let rgba = resize_rgba8(src.pixels(), src.width(), src.height(), dest_w, dest_h, image.quality);

        // 应用整体 opacity：预乘到 alpha 通道（frame 透明底，src-over 合成正确）。
        // 位图以 **预乘 RGBA8 字节** 构造：vello_cpu 0.3 的 `Pixmap::from_parts` 收 `Vec<u8>`
        // （旧版收 `Vec<PremulRgba8>`），配合默认 `PixelMetadata`（已预乘 + 可能含透明）。
        let mut dest_pixels: Vec<u8> = vec![0u8; (frame_w * frame_h * 4) as usize];
        let src_pixels: Vec<[u8; 4]> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let [r, g, b, a] = [p[0], p[1], p[2], p[3]];
                // 四舍五入而非截断，减少大批量像素上的系统性偏暗。
                let a = ((a as f64) * op).round() as u8;
                [premul(r, a), premul(g, a), premul(b, a), a]
            })
            .collect();

        // blit 到 frame 位图：`Tile` 时源按整幅图回卷（平铺），其余按 offx/offy 平移、越界即被
        // frame 裁剪。位图按 1/k 分辨率栅格化，故偏移量同样除以 k。
        let ox = (offx / k).floor() as i64;
        let oy = (offy / k).floor() as i64;
        let tile = image.object_fit == crate::render::ObjectFit::Tile;
        for row in 0..(frame_h as i64) {
            for col in 0..(frame_w as i64) {
                let (sx, sy) = if tile {
                    (
                        (col - ox).rem_euclid(dest_w as i64),
                        (row - oy).rem_euclid(dest_h as i64),
                    )
                } else {
                    let (sx, sy) = (col - ox, row - oy);
                    if sx < 0 || sx >= dest_w as i64 || sy < 0 || sy >= dest_h as i64 {
                        continue;
                    }
                    (sx, sy)
                };
                let sidx = (sy * dest_w as i64 + sx) as usize;
                let didx = (row * frame_w as i64 + col) as usize * 4;
                dest_pixels[didx..didx + 4].copy_from_slice(&src_pixels[sidx]);
            }
        }

        let dest_pixmap = VelloPixmap::from_parts(
            dest_pixels,
            frame_w as u16,
            frame_h as u16,
            // 显式声明预乘 + 可能含透明，不信任上游 default 的变动（此处位图由上方手工预乘）。
            PixelMetadata::new(vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied, true),
        );
        let brush = vello_cpu::Image {
            image: vello_cpu::ImageSource::Pixmap(std::sync::Arc::new(dest_pixmap)),
            sampler: vello_cpu::peniko::ImageSampler::default(),
        };
        self.ctx.set_paint(brush);
        // Image paint 以 pixmap 像素坐标 (0,0) 起始绘制；用 paint transform 把它平移到
        // frame 原点（frame 大小即为裁剪框）。位图按 1/k 分辨率栅格化，故再放大 k 倍
        // 铺回原尺寸的 frame（k=1 时等价于纯平移）。
        let rect = VRect::new(fx, fy, fx + fw, fy + fh);
        self.ctx
            .set_paint_transform(vello_cpu::kurbo::Affine::translate((fx, fy)) * vello_cpu::kurbo::Affine::scale(k));
        self.ctx.fill_rect(&rect);
        self.ctx.reset_paint_transform();
    }

    fn draw_text(
        &mut self,
        spans: &[crate::text::RichSpan],
        position: Point,
        style: &TextStyle,
        layout: Option<&crate::text::TextLayout>,
        color: Option<Color>,
    ) {
        use vello_cpu::kurbo::Affine;

        // 优先使用调用者提供的 layout（直接借用，避免整体克隆）；否则经统一
        // TLS 上下文现场排版（layout_text）持有临时 layout。
        let owned_layout;
        let layout = match layout {
            Some(l) => l,
            None => {
                owned_layout = crate::text::layout_text(spans, style.max_width);
                &owned_layout
            }
        };

        // 局部变换：若节点带 transform，已由 push_transform 处理；这里仅处理文本自身旋转。
        // 锚点语义（canvas fillText）：把文本块在局部坐标中平移 (dx, dy)，使锚点落在
        // position。dx 由 align（水平），dy 由 baseline（垂直）决定；旋转绕锚点。
        let m = crate::text::layout_metrics(layout);
        let dx = match style.align {
            crate::text::TextAlign::Left | crate::text::TextAlign::Justify => 0.0,
            crate::text::TextAlign::Center => -m.width / 2.0,
            crate::text::TextAlign::Right => -m.width,
        };
        let dy = -style.baseline.anchor_offset(&m) - style.baseline_shift;
        let transform =
            Affine::translate((position.x, position.y)) * Affine::rotate(style.rotation) * Affine::translate((dx, dy));

        // 文本背景（行内高亮）：在 layout 局部坐标 [0,0]×[w,h] 画矩形，经 transform
        // 映射到节点坐标，与 glyph 精确定位一致。注意：背景在 push 文本变换**之前**
        // 绘制——bg_rect 已手工变换到场景坐标，且 draw_rect 内部还会应用当前 ctx
        // transform，提前 push 会双重施加。
        if let Some(bg) = style.background_color {
            // kurbo Affine 不支持直接乘 Rect，手动变换对角点得 AABB。
            let p0 = transform * VPoint::new(0.0, 0.0);
            let p1 = transform * VPoint::new(m.width, m.height);
            let bg_rect = Rect::from_points(p0, p1);
            let style = crate::render::FillStrokeStyle::fill(bg);
            self.draw_rect(bg_rect, &style);
        }

        // 文本块变换（旋转绕锚点 + align/baseline 锚点平移）必须作为**整个 glyph run
        // 的 scene transform**经 `set_transform` 生效，与 Group 的 push_transform
        // 同构（与父变换复合后入栈，画完 pop 恢复）。
        //
        // 历史坑：曾把该变换传给 glifo 的 `glyph_transform`——那是**逐字形**、在
        // glyph 定位之后才施加的 transform（官方用途仅为 skew 伪造斜体，见
        // `DrawProps::positioned_transform`：位置只过 run transform 的线性部分，
        // 轮廓过 run*glyph 全量）。于是每个字符绕**自身**位置旋转、字符间的相对
        // 位置却不旋转，表现为"PNG 里单个字符旋转"，而 SVG 的
        // `<text transform="rotate(...)">` 是整体旋转——两端不一致。
        let combined = match self.transform_stack.last() {
            Some(parent) => *parent * transform,
            None => transform,
        };

        for line in &layout.lines {
            // 字形坐标相对**各自行首**，行间位移只在 `line.bounds.y` 里。
            // 少了这一步，多行文本会全部叠在第一行上（换行消息里表现为糊成一团）。
            let line_transform = combined * Affine::translate((0.0, line.bounds.y0));
            self.ctx.set_transform(line_transform);
            self.transform_stack.push(line_transform);
            for run in &line.runs {
                let glyphs: Vec<vello_cpu::Glyph> = run
                    .glyphs
                    .iter()
                    .map(|g| vello_cpu::Glyph {
                        id: g.id,
                        x: g.x,
                        y: g.y,
                    })
                    .collect();
                if glyphs.is_empty() {
                    continue;
                }

                // 从自闭环的字体字节取 vello 字体：按 `Arc` 指针缓存，避免每个 run、每一帧
                // 复制整份字体文件（10–20 MB 的中文字体尤其明显）。
                let font_data = self.font_data_for(run);
                // 绘制边界已经解析出有效色时以它为准（排版载荷因此可以是纯几何、可共享）。
                let paint = color.unwrap_or(run.color);
                self.ctx.set_paint(self.to_vello(&paint));
                // vello_cpu 0.3：`fill_glyphs` 返回 `Result`——个别字形失败时为 Err，
                // 但其余字形仍会绘制；这里按"尽力绘制"处理，忽略错误。
                let _ = self
                    .ctx
                    .glyph_run(&mut self.resources, &font_data)
                    .font_size(run.font_size)
                    .fill_glyphs(glyphs.into_iter());
            }
            self.pop_transform();
        }
    }

    fn push_transform(&mut self, t: Affine) {
        let a = t;
        let combined = match self.transform_stack.last() {
            Some(parent) => *parent * a,
            None => a,
        };
        self.ctx.set_transform(combined);
        self.transform_stack.push(combined);
    }

    fn pop_transform(&mut self) {
        self.transform_stack.pop();
        match self.transform_stack.last() {
            Some(t) => self.ctx.set_transform(*t),
            None => self.ctx.set_transform(vello_cpu::kurbo::Affine::IDENTITY),
        }
    }

    fn push_opacity(&mut self, opacity: f64) {
        // Isolated layer: the alpha scales the *composited result* of the scope, so a node /
        // layer with overlapping children matches SVG's `<g opacity>` (the previous
        // per-primitive alpha multiplication darkened overlaps).
        self.ctx
            .push_layer(None, None, Some(opacity.clamp(0.0, 1.0) as f32), None, None);
    }

    fn pop_opacity(&mut self) {
        self.ctx.pop_layer();
    }

    fn push_blend(&mut self, mode: BlendMode) {
        // Isolated blend layer: the scope's content is composited with the backdrop using `mode`
        // (matching SVG `mix-blend-mode`).
        self.ctx.push_layer(None, Some(to_peniko_blend(mode)), None, None, None);
    }

    fn pop_blend(&mut self) {
        self.ctx.pop_layer();
    }

    fn push_mask(&mut self, mask: &crate::render::Mask) {
        // The mask is a canvas-sized alpha bitmap applied when compositing the layer.
        let m = self.build_mask(mask);
        self.ctx.push_layer(None, None, None, Some(m), None);
    }

    fn pop_mask(&mut self) {
        self.ctx.pop_layer();
    }

    fn push_filter(&mut self, filter: &crate::render::Filter) {
        self.ctx
            .push_layer(None, None, None, None, Some(to_vello_filter(filter)));
    }

    fn pop_filter(&mut self) {
        self.ctx.pop_layer();
    }

    fn push_color_matrix(&mut self, matrix: ColorMatrix) {
        // Compose with the enclosing scope: a child's matrix is applied to the raw colours, its
        // ancestors' afterwards (matching the SVG backend).
        let composed = match self.color_matrices.last() {
            Some(outer) => matrix.then(*outer),
            None => matrix,
        };
        self.color_matrices.push(composed);
    }

    fn pop_color_matrix(&mut self) {
        self.color_matrices.pop();
    }

    fn push_antialias(&mut self, enabled: bool) {
        self.antialias_stack.push(enabled);
        // vello: `None` = area (anti-aliased) coverage, `Some(threshold)` = binary coverage.
        self.ctx.set_aliasing_threshold(if enabled { None } else { Some(0) });
    }

    fn pop_antialias(&mut self) {
        self.antialias_stack.pop();
        let enabled = self.antialias_stack.last().copied().unwrap_or(true);
        self.ctx.set_aliasing_threshold(if enabled { None } else { Some(0) });
    }

    fn push_clip(&mut self, clip: &crate::render::Clip) {
        // vello_cpu 的 clip 路径按当前 transform（clip_path_transform）应用；
        // 我们 push_transform 已设置 ctx transform，故 clip 与节点变换一致复合。
        let path = clip.to_bezpath();
        self.ctx.push_clip_path(&path);
    }

    fn pop_clip(&mut self) {
        self.ctx.pop_clip();
    }
}

/// 把整窗背景位图裁成 `origin` 处 `out_w×out_h` 的**预乘** RGBA 补丁。
///
/// 只有像素尺寸与整窗物理尺寸一致时才生成；不一致返回 `None`，调用方回退背景色
/// （隐式缩放的代价不可控，而且流式内容本来就该按画布尺寸出图）。
fn background_prefill(
    image: &crate::render::SceneImage,
    origin: (f64, f64),
    viewport: (f64, f64),
    out_w: u16,
    out_h: u16,
) -> Option<Vec<u8>> {
    let pixmap = &image.pixmap;
    if pixmap.width() != viewport.0 as u32 || pixmap.height() != viewport.1 as u32 {
        return None;
    }
    let (vw, vh) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let (ox, oy) = (origin.0 as i64, origin.1 as i64);
    let (ow, oh) = (i64::from(out_w), i64::from(out_h));
    let src = pixmap.pixels();
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for row in 0..oh {
        let sy = oy + row;
        if sy < 0 || sy >= vh {
            continue;
        }
        for col in 0..ow {
            let sx = ox + col;
            if sx < 0 || sx >= vw {
                continue;
            }
            let s = ((sy * vw + sx) * 4) as usize;
            let d = ((row * ow + col) * 4) as usize;
            let a = src[s + 3];
            if a == 255 {
                out[d..d + 4].copy_from_slice(&src[s..s + 4]);
            } else if a > 0 {
                out[d] = premul(src[s], a);
                out[d + 1] = premul(src[s + 1], a);
                out[d + 2] = premul(src[s + 2], a);
                out[d + 3] = a;
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests;
