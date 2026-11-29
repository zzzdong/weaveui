//! 文本底座：排版 IR、parley 上下文、测量缓存与编辑器支撑。
//!
//! 全 crate **只有这一层**接触 `parley`：
//!
//! - `context`：进程级共享字体集合 + 每线程 TLS `FontContext` / `LayoutContext`，
//!   静态文本测量与 `editor::TextEditor` 共用同一份上下文，保证编辑几何与字形绘制同源。
//! - `style` / `layout`：自包含的文本 IR（`TextStyle` / `TextLayout` / `RichSpan`），
//!   渲染层只消费这份 IR，不认识 parley。
//! - `measure`：[`TextEngine`] 把 `FontSpec` 翻译成样式并缓存测量结果，是
//!   `layout::MeasureProvider` 的数据来源（适配器在组合根 `runtime::measure`）。
//!
//! ## 单一真源
//!
//! 排版结果以 `Arc<TextLayout>` 的形式随 `MeasureOutput.payload` 回写到 `TextState.shape`，
//! 绘制时复用同一份；编辑器持有的 `parley::Layout<Color>` 经 `layout_from_parley`
//! 转成同一 IR。**不存在第二套排版**。
//!
//! ## 颜色不属于几何
//!
//! 测量一律用中性色整形，缓存键只含内容 + 字体 + 约束宽度；排版载荷只承载几何，
//! 由 `scene::build::text_node` 在绘制边界把有效色注入 `run.color`。
//! 换色 / hover 变色只需 `Repaint`，不会让几何缓存失效、不会触发重排。

mod context;
mod font;
mod layout;
mod measure;
mod style;

pub use context::{
    FontSource, GenericFamily, layout_from_parley, layout_metrics, layout_text, line_height_property, measure_text,
    register_font, register_font_generic, with_parley_context,
};
pub use font::FontSpec;
pub use layout::*;
pub use measure::{DEFAULT_CACHE_CAPACITY, SHAPE_COLOR, TextEngine, TextMeasureResult, to_text_style};
pub use style::*;

/// parley 的唯一出口：编辑器直接使用 `PlainEditor` / `StyleProperty` 时从这里取。
///
/// 其他层（element / layout / runtime / widget / scene / render / platform）不得出现 `parley::` 路径。
pub use parley;
