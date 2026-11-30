//! 区域渲染与回写（DESIGN §11）。
//!
//! 三步：把物理损伤区域换算成逻辑剔除矩形 → `render_scene_region` 只光栅化该区域
//! → 覆盖拷回持久帧缓冲。静止帧不进这里（`Damage::take()` 返回 `None`）。

use std::time::Instant;

use crate::render::VelloPixmapRenderer;

use crate::dom::Dom;
use crate::geom::{Rect, Size, rect};

use super::FrameBuffer;
use super::build::{CaretPhase, build_scene};

/// 区域剔除向外扩的逻辑像素数：至少覆盖 1 个**物理**像素的抗锯齿余量。
///
/// `scale > 1` 时 1 逻辑像素已经超过 1 物理像素，保持 `1.0`；`scale < 1`（分数 DPI）时
/// 必须放大到 `1 / scale`，否则边缘抗锯齿像素会被切掉。剔除只在这一处换算。
#[must_use]
pub fn aa_margin(scale: f64) -> f64 {
    (1.0 / scale.max(0.01)).max(1.0)
}

/// 一次区域渲染的结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderStats {
    /// 实际重画的物理像素矩形。
    pub region: Rect,
    /// 放进场景的节点数。
    pub scene_nodes: usize,
    /// 实体表 → 场景 IR 的耗时（毫秒）。
    pub build_ms: f64,
    /// 区域光栅化 + 拷回帧缓冲的耗时（毫秒）。
    pub raster_ms: f64,
}

/// 持有 `visual` 后端与 DPI 缩放的渲染器。
pub struct SceneRenderer {
    renderer: VelloPixmapRenderer,
    scale: f64,
    /// 整窗背景位图（终端 / 视频 / 画布）。每帧场景构建后挂到 `Scene` 上。
    background_image: Option<crate::render::SceneImage>,
}

impl SceneRenderer {
    /// 按物理尺寸与 DPI 缩放建渲染器。
    #[must_use]
    pub fn new(width: u32, height: u32, scale: f64) -> Self {
        Self {
            renderer: VelloPixmapRenderer::new(width, height),
            scale: scale.max(0.01),
            background_image: None,
        }
    }

    /// 设置整窗背景位图（`None` 关闭）。
    pub fn set_background_image(&mut self, image: Option<crate::render::SceneImage>) {
        self.background_image = image;
    }

    /// DPI 缩放。
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// 改变物理尺寸与缩放：复用光栅器以保留字体 / 字形图集缓存。
    pub fn resize(&mut self, width: u32, height: u32, scale: f64) {
        self.renderer.resize(width, height);
        self.scale = scale.max(0.01);
    }

    /// 只重画 `region`（物理像素、已整数对齐且落在帧内）并拷回。
    ///
    /// `store` 必须是**已完成布局**的实体表；本函数不触发布局。
    ///
    /// # Panics
    ///
    /// `region` 超出帧缓冲或尺寸被 u16 钳制时会 panic——静默裁剪会掩盖调用方的坐标错误。
    pub fn render_region(
        &mut self,
        store: &Dom,
        frame: &mut FrameBuffer,
        region: Rect,
        caret: CaretPhase,
    ) -> RenderStats {
        // vello_cpu 的画布边长是 u16；超过上限会在 `as u16` 处静默截断，
        // 直到 blit 才以"位图尺寸不符"炸开。错误必须在根因处暴露。
        assert!(
            frame.width() <= u16::MAX as u32 && frame.height() <= u16::MAX as u32,
            "物理窗口尺寸 {}x{} 超过 vello 画布上限 {}",
            frame.width(),
            frame.height(),
            u16::MAX
        );
        let scale = self.scale;
        // `viewport` 必须是整窗物理尺寸：它只用于算 meet fit，传区域尺寸会把场景整体缩放。
        let viewport = (f64::from(frame.width()), f64::from(frame.height()));
        let logical = Size::new(frame.width() as f64 / scale, frame.height() as f64 / scale);
        // 向外扩抗锯齿余量，避免取整边界上的图元被误剔；多画一点无害，少画会缺内容。
        let margin = aa_margin(scale);
        let cull = rect(
            region.min_x() / scale,
            region.min_y() / scale,
            region.width() / scale,
            region.height() / scale,
        )
        .inflate(margin, margin);

        let build_start = Instant::now();
        let mut built = build_scene(store, logical, scale, Some(cull), caret);
        if let Some(image) = &self.background_image {
            built.scene.background_image = Some(image.clone());
        }
        let build_ms = build_start.elapsed().as_secs_f64() * 1000.0;

        let raster_start = Instant::now();
        let patch = self.renderer.render_scene_region(
            &built.scene,
            viewport,
            (region.min_x(), region.min_y()),
            region.width() as u16,
            region.height() as u16,
        );
        frame.blit(region, &patch);
        RenderStats {
            region,
            scene_nodes: built.drawn,
            build_ms,
            raster_ms: raster_start.elapsed().as_secs_f64() * 1000.0,
        }
    }
}
