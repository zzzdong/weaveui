//! 渲染后端接口与真实实现：由 `runtime` 注入，接口归 `scene` 层所有。

use crate::dom::Dom;
use crate::geom::Rect;

use super::{CaretPhase, FrameBuffer, RenderStats, SceneRenderer};

/// 渲染后端：只重画 `region`（物理像素）并写回帧缓冲。
pub trait Renderer {
    /// 重画一个区域；`caret` 是插入符的本轮相位。
    fn render(&mut self, store: &Dom, frame: &mut FrameBuffer, region: Rect, caret: CaretPhase) -> RenderStats;

    /// 物理尺寸或 DPI 变化时重建后端。
    ///
    /// 必须同时收到宽高：只传 scale 会让后端沿用旧的物理尺寸，
    /// 缩放后区域光栅化的画布大小与帧缓冲不一致。
    fn resize(&mut self, width: u32, height: u32, scale: f64);

    /// 设置整窗背景位图（`None` 关闭）。
    ///
    /// 后端按"先铺背景位图、再画场景图元"合成；像素尺寸与画布不一致时忽略它，
    /// 回退到 `Scene::background`（由后端自行判定并记录，不需要调用方换算）。
    fn set_background_image(&mut self, image: Option<crate::render::SceneImage>);
}

/// `render::cpu` 的区域光栅化 + 持久帧缓冲覆盖回写。
///
/// 尺寸与缩放只属于 `SceneRenderer`：这里不再存第二份（此前三个字段只写不读）。
pub struct VelloRenderer {
    inner: SceneRenderer,
}

impl VelloRenderer {
    /// 按物理尺寸与 DPI 缩放创建。
    #[must_use]
    pub fn new(width: u32, height: u32, scale: f64) -> Self {
        Self {
            inner: SceneRenderer::new(width, height, scale),
        }
    }
}

impl Renderer for VelloRenderer {
    fn render(&mut self, store: &Dom, frame: &mut FrameBuffer, region: Rect, caret: CaretPhase) -> RenderStats {
        self.inner.render_region(store, frame, region, caret)
    }

    fn resize(&mut self, width: u32, height: u32, scale: f64) {
        self.inner = SceneRenderer::new(width, height, scale.max(0.01));
    }

    fn set_background_image(&mut self, image: Option<crate::render::SceneImage>) {
        self.inner.set_background_image(image);
    }
}
