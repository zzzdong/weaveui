//! 文本引擎：`MeasureProvider` 的唯一实现（DESIGN §8.2）。
//!
//! 职责只有两条：
//!
//! 1. 把 [`FontSpec`] 翻译成 `crate::text::TextStyle`；
//! 2. 调 `measure_text` 并**缓存**结果（键 = 内容 + 字体 + 约束宽度）。
//!
//! `layout::MeasureProvider` 的实现不在这一层——它由组合根 `runtime::measure`
//! 适配，这样 `layout` 与 `text` 互不依赖，且布局与插入符定位共用同一份引擎缓存。
//!
//! ## 缓存为什么是单层
//!
//! 设计原本想要"整形缓存 + 换行缓存"两层。但 `text` 布局只暴露
//! `measure_text(spans, max_width)` / `layout_text(spans, max_width)` 这两个
//! **整形 + 换行一体**的入口，没有"只整形不换行"的中间产物可复用。强行拆两层
//! 需要先改上游，收益（同一段文字在多个宽度下复用整形结果）在 v0.1 的短文本场景里
//! 还看不出来。因此先做单层三元组缓存，等 M2 数据或长文本场景需要时再回到上游加
//! shaping 入口（已记入 PLAN 偏差）。
//!
//! ## 颜色不属于几何
//!
//! 可见颜色是渲染属性（取决于交互态、状态覆盖与父节点继承），不是几何输入：
//! 这里一律用中性色整形，缓存键只含内容 + 字体 + 约束宽度；排版载荷只承载几何，
//! 由 `scene::build` 在绘制边界通过 `render::Element::Text::color` 交给后端。
//!
//! 于是换色 / hover 变色只需 `Repaint`，不会让几何缓存失效、不会触发重排，
//! 缓存里的 `Arc<TextLayout>` 也**不会被任何绘制路径改写**（阶段 13c 之前靠
//! `Arc::make_mut` 写 `run.color`，每帧每文本深拷贝整份排版）。
//!
//! ## 溢满策略：FIFO 淘汰 + 命中率
//!
//! 早期实现满了就**停止插入**，长列表滚动 / 窗口连续改宽会把它永久冻在
//! "零缓存"状态且不可观测。现在按插入顺序淘汰最旧一条，并记录命中 / 未命中次数
//! （[`TextEngine::stats`]），让"缓存是否在退化"变成可查的事实。

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use super::FontSpec;

use crate::text::{FontStyle, FontWeight, RichSpan, TextLayout, TextStyle, measure_text};

use crate::geom::{Color, Size};

/// 默认缓存容量（条）。满了按插入顺序淘汰最旧一条（FIFO）。
pub const DEFAULT_CACHE_CAPACITY: usize = 512;

/// 整形期写入排版载荷的中性色。
///
/// [`TextStyle`] 必须带一个颜色，但这个值没有任何语义：绘制边界的有效色由
/// `render::Element::Text::color` 提供（后端优先采用它）。它不参与缓存键、不参与失效判定。
pub const SHAPE_COLOR: Color = Color::BLACK;

/// 缓存的观测值：命中 / 未命中次数。用来发现"缓存实际上一直在失效"这类退化。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// 命中次数。
    pub hits: u64,
    /// 未命中次数（含不可缓存的容量 0）。
    pub misses: u64,
}

impl CacheStats {
    /// 命中率（总次数为 0 时为 `None`）。
    #[must_use]
    pub fn hit_rate(self) -> Option<f64> {
        let total = self.hits + self.misses;
        (total > 0).then(|| self.hits as f64 / total as f64)
    }
}

/// 一次测量的结果。
#[derive(Debug, Clone)]
pub struct TextMeasureResult {
    /// 文本块尺寸（逻辑像素）。
    pub size: Size,
    /// 实际使用的换行约束；绘制必须复用它（§7.4）。
    pub wrap_width: Option<f64>,
    /// 排版结果，随 `MeasureOutput.payload` 回写到 `TextData.shape`。
    pub layout: Arc<TextLayout>,
}

/// 文本引擎。`MeasureProvider` 的 `&self` 接口要求缓存走内部可变性（单线程 `RefCell`）。
pub struct TextEngine {
    capacity: usize,
    cache: RefCell<HashMap<CacheKey, TextMeasureResult>>,
    /// 插入顺序（FIFO 淘汰用）；只保存键，值仍在 `cache` 里。
    order: RefCell<VecDeque<CacheKey>>,
    stats: Cell<CacheStats>,
}

impl TextEngine {
    /// 用默认容量建一个引擎。
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CACHE_CAPACITY)
    }

    /// 指定缓存容量（0 表示完全不缓存，便于对照测试）。
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            cache: RefCell::new(HashMap::new()),
            order: RefCell::new(VecDeque::new()),
            stats: Cell::new(CacheStats::default()),
        }
    }

    /// 当前缓存条数。
    #[must_use]
    pub fn cache_len(&self) -> usize {
        self.cache.borrow().len()
    }

    /// 累计命中 / 未命中次数。
    #[must_use]
    pub fn stats(&self) -> CacheStats {
        self.stats.get()
    }

    /// 清空缓存（字体注册变化后必须调用，否则旧排版结果会被复用）。
    pub fn clear_cache(&self) {
        self.cache.borrow_mut().clear();
        self.order.borrow_mut().clear();
    }

    /// 测量一段文本。
    ///
    /// `max_width` 是本次的换行约束（`None` = 不换行）。颜色不参与：排版载荷里的
    /// 中性色会被 `scene` 在绘制期覆写（见模块文档）。
    #[must_use]
    pub fn measure(&self, content: &str, font: &FontSpec, max_width: Option<f64>) -> TextMeasureResult {
        let key = CacheKey::new(content, font, max_width);

        if let Some(hit) = self.cache.borrow().get(&key).cloned() {
            self.bump(|stats| stats.hits += 1);
            return hit;
        }
        self.bump(|stats| stats.misses += 1);

        let style = to_text_style(font, SHAPE_COLOR);
        let spans = [RichSpan::new(content, style)];
        let measured = measure_text(&spans, max_width);

        let result = TextMeasureResult {
            size: Size::new(measured.size.width, measured.size.height),
            wrap_width: max_width,
            layout: measured.layout,
        };

        if self.capacity > 0 {
            let mut cache = self.cache.borrow_mut();
            let mut order = self.order.borrow_mut();
            // FIFO 淘汰：满了就扔掉最旧的一条，而不是"满了以后永远不再插入"。
            // 后者会让长列表滚动 / 连续改宽把缓存静默冻死（命中率归零且不可观测）。
            while cache.len() >= self.capacity {
                let Some(oldest) = order.pop_front() else { break };
                cache.remove(&oldest);
            }
            if cache.insert(key.clone(), result.clone()).is_none() {
                order.push_back(key);
            }
        }
        result
    }

    fn bump(&self, f: impl FnOnce(&mut CacheStats)) {
        let mut stats = self.stats.get();
        f(&mut stats);
        self.stats.set(stats);
    }
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for TextEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextEngine")
            .field("capacity", &self.capacity)
            .field("cached", &self.cache.borrow().len())
            .finish()
    }
}

/// 把 [`FontSpec`] 翻成 [`TextStyle`]。
///
/// `color` 是**绘制期**的有效色；测量走 [`SHAPE_COLOR`]，两者互不干扰。
#[must_use]
pub fn to_text_style(font: &FontSpec, color: Color) -> TextStyle {
    let mut style = TextStyle::new(
        Color::new(color.r, color.g, color.b, color.a),
        font.size,
        font.family.as_deref().unwrap_or("sans-serif"),
    );

    if font.weight != 400 {
        style.font_weight = FontWeight::from_value(f32::from(font.weight));
    }
    if font.italic {
        style.font_style = FontStyle::Italic;
    }
    style.line_height = font.line_height;
    style
}

/// 缓存键：内容 + 字体 + 约束宽度。
///
/// `f64` 字段用 `to_bits` 比较，避免 `NaN`/`-0.0` 带来的 `Eq` 问题。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    content: Arc<str>,
    family: Option<Arc<str>>,
    size_bits: u64,
    weight: u16,
    italic: bool,
    line_height_bits: Option<u64>,
    width_bits: Option<u64>,
}

impl CacheKey {
    fn new(content: &str, font: &FontSpec, max_width: Option<f64>) -> Self {
        Self {
            // 内容按值进 key：调用方可以随时丢弃自己的字符串
            content: Arc::from(content),
            family: font.family.clone(),
            size_bits: font.size.to_bits(),
            weight: font.weight,
            italic: font.italic,
            line_height_bits: font.line_height.map(f64::to_bits),
            width_bits: max_width.map(f64::to_bits),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> FontSpec {
        FontSpec::default()
    }

    #[test]
    fn measuring_text_returns_a_positive_size() {
        let engine = TextEngine::new();
        let result = engine.measure("Hello", &font(), None);

        assert!(result.size.width > 0.0, "width = {}", result.size.width);
        assert!(result.size.height > 0.0, "height = {}", result.size.height);
        assert_eq!(result.wrap_width, None);
    }

    #[test]
    fn empty_text_still_reports_a_line_height() {
        let engine = TextEngine::new();
        let result = engine.measure("", &font(), None);

        // 空串不是"零尺寸"：排版仍会给出一个行高（以及一个很小的 caret advance），
        // 因此不能用 `== 0.0` 断言宽度。
        assert!(result.size.width < 10.0, "空串宽度应接近 0，实际 {}", result.size.width);
        assert!(result.size.height > 0.0, "空串仍占一行高");
    }

    #[test]
    fn repeated_measure_reuses_the_same_layout() {
        let engine = TextEngine::new();
        let a = engine.measure("cache me", &font(), Some(200.0));
        let b = engine.measure("cache me", &font(), Some(200.0));

        assert!(
            Arc::ptr_eq(&a.layout, &b.layout),
            "同一三元组必须命中缓存，返回同一份排版"
        );
        assert_eq!(engine.cache_len(), 1);
    }

    #[test]
    fn different_width_misses_the_cache() {
        let engine = TextEngine::new();
        let a = engine.measure("cache me", &font(), Some(200.0));
        let b = engine.measure("cache me", &font(), Some(120.0));

        assert!(!Arc::ptr_eq(&a.layout, &b.layout));
        assert_eq!(engine.cache_len(), 2);
    }

    #[test]
    fn different_font_misses_the_cache() {
        let engine = TextEngine::new();
        let a = engine.measure("same text", &font(), None);

        let other = FontSpec {
            size: 24.0,
            ..FontSpec::default()
        };
        let b = engine.measure("same text", &other, None);

        assert!(!Arc::ptr_eq(&a.layout, &b.layout));
        assert!(b.size.height > a.size.height, "字号变大，行高必须变大");
    }

    #[test]
    fn a_full_cache_evicts_the_oldest_entry_instead_of_freezing() {
        let engine = TextEngine::with_capacity(2);
        let first = engine.measure("first", &font(), None);
        let _ = engine.measure("second", &font(), None);
        let third = engine.measure("third", &font(), None);
        assert_eq!(engine.cache_len(), 2, "容量上限仍然生效");

        // 最旧的一条被淘汰：重新测量会得到新的排版（而不是永久不再插入）。
        let again = engine.measure("first", &font(), None);
        assert!(!Arc::ptr_eq(&first.layout, &again.layout), "旧条目必须已被淘汰");
        assert!(!Arc::ptr_eq(&third.layout, &again.layout));

        // 最近插入的仍在缓存里。
        let repeat = engine.measure("third", &font(), None);
        assert!(Arc::ptr_eq(&third.layout, &repeat.layout));
    }

    #[test]
    fn stats_expose_hits_and_misses() {
        let engine = TextEngine::new();
        let _ = engine.measure("stats", &font(), None);
        let _ = engine.measure("stats", &font(), None);
        let stats = engine.stats();
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.hit_rate(), Some(0.5));
    }

    #[test]
    fn zero_capacity_never_caches() {
        let engine = TextEngine::with_capacity(0);
        let a = engine.measure("no cache", &font(), None);
        let b = engine.measure("no cache", &font(), None);

        assert_eq!(engine.cache_len(), 0);
        assert!(!Arc::ptr_eq(&a.layout, &b.layout));
    }

    #[test]
    fn wrapping_reduces_the_line_width() {
        let engine = TextEngine::new();
        let single = engine.measure("the quick brown fox jumps", &font(), None);
        let wrapped = engine.measure("the quick brown fox jumps", &font(), Some(60.0));

        assert!(
            wrapped.size.width <= single.size.width,
            "换行后的宽度 {} 不应超过单行宽度 {}",
            wrapped.size.width,
            single.size.width
        );
        assert!(wrapped.size.height >= single.size.height, "换行只会增加行数");
        assert_eq!(wrapped.wrap_width, Some(60.0));
    }

    #[test]
    fn clear_cache_forces_a_new_layout() {
        let engine = TextEngine::new();
        let a = engine.measure("clear me", &font(), None);
        engine.clear_cache();
        assert_eq!(engine.cache_len(), 0);

        let b = engine.measure("clear me", &font(), None);
        assert!(!Arc::ptr_eq(&a.layout, &b.layout));
    }

    #[test]
    fn style_mapping_keeps_size_family_and_line_height() {
        let font = FontSpec {
            family: Some(Arc::from("monospace")),
            size: 18.0,
            line_height: Some(30.0),
            weight: 700,
            italic: true,
        };
        let style = to_text_style(&font, Color::BLACK);

        assert_eq!(style.font_size, 18.0);
        assert_eq!(style.font_family, "monospace");
        assert_eq!(style.line_height, Some(30.0));
        assert_eq!(style.font_weight, FontWeight::Bold);
        assert_eq!(style.font_style, FontStyle::Italic);
    }
}
