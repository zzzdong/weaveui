//! 样式：布局字段与视觉字段**分组存放**，以便幂等写入时精确判断"变了哪一类"。
//!
//! 分组不是审美选择，而是正确性要求：`set_layout` / `set_visual` 的幂等比较必须各判各的
//! "布局字段是否变化"与"视觉字段是否变化"（DESIGN §12.3）。
//! 如果 `Style` 是一个扁平结构、手写 30 个字段的逐项比较，漏一个字段就会变成
//! "改了尺寸却不重排"这类静默 bug；分组后比较退化为两次 `PartialEq`。

use super::interaction::{Cursor, PointerEvents};
use crate::geom::{Affine, Color, Corners, Edges, Point, Rect, Size, around, is_identity};

/// 字体整形参数的真实定义在文本底座（`crate::text::FontSpec`）。
///
/// 声明面把它当纯值使用，`layout::measure` 只做再导出。
pub use crate::text::FontSpec;

/// 长度：显式像素或 `Auto`。
///
/// `Auto` 映射到 `FlexStyle` 时写成 `f64::NAN`（与 `Undefined` 同值），
/// 因此**判定一律走 [`Length::is_defined`]**，不要拿它和浮点数直接比较。
#[derive(Debug, Clone, Copy, Default)]
pub enum Length {
    /// 未指定，由内容 / flex 规则决定。
    #[default]
    Auto,
    /// 显式像素值（逻辑像素）。
    Px(f64),
}

impl PartialEq for Length {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            // 非有限值与 Auto 同义；不能用派生比较，否则 NaN != NaN 会让幂等写入
            // 永远判脏，静止帧零开销契约被破坏。
            (Self::Auto, Self::Auto) => true,
            (Self::Px(a), Self::Px(b)) if a.is_finite() && b.is_finite() => a == b,
            (a, b) => !a.is_defined() && !b.is_defined(),
        }
    }
}

impl Length {
    /// 显式像素。
    #[must_use]
    pub const fn px(value: f64) -> Self {
        Self::Px(value)
    }

    /// 是否为确定的长度（`Auto` 与非有限值都算未定）。
    #[must_use]
    pub fn is_defined(self) -> bool {
        matches!(self, Self::Px(v) if v.is_finite())
    }

    /// 解析成 `FlexStyle` 用的 `f64`：`Auto` ⇒ `NAN`。
    ///
    /// 只应在映射到布局引擎时调用；其余场合用 [`Length::is_defined`]。
    #[must_use]
    pub fn resolve(self) -> f64 {
        match self {
            Self::Px(v) if v.is_finite() => v,
            Self::Px(_) | Self::Auto => f64::NAN,
        }
    }

    /// 取值，`Auto` 用 `fallback` 兜底。
    #[must_use]
    pub fn unwrap_or(self, fallback: f64) -> f64 {
        match self {
            Self::Px(v) if v.is_finite() => v,
            _ => fallback,
        }
    }
}

/// 参与布局的 display 类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    /// 参与 flex 布局。
    #[default]
    Flex,
    /// 参与简易 Grid 布局（表单型二维对齐）。
    Grid,
    /// 不参与布局与绘制（等同于 `display: none`）。
    None,
}

/// Grid 列轨道尺寸。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GridTrackSize {
    /// 固定逻辑像素。
    Px(f64),
    /// 剩余空间权重。
    Fr(f64),
    /// 由占用该轨道的子项测量决定。
    Auto,
}

/// Grid 列轨道表：内联定长数组，保持 `LayoutStyle: Copy`。
#[derive(Debug, Clone, Copy)]
pub struct GridTracks {
    items: [GridTrackSize; Self::MAX],
    len: usize,
}

impl GridTracks {
    /// 最多支持的列轨道数。
    pub const MAX: usize = 12;

    /// 从切片构造；超出上限直接 panic（声明错误应在构建期暴露）。
    #[must_use]
    pub fn new(tracks: &[GridTrackSize]) -> Self {
        assert!(tracks.len() <= Self::MAX, "Grid 列轨道数超过 {}", Self::MAX);
        let mut items = [GridTrackSize::Auto; Self::MAX];
        items[..tracks.len()].copy_from_slice(tracks);
        Self {
            items,
            len: tracks.len(),
        }
    }

    /// 轨道数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// 是否没有声明轨道（求解时视为一个 Auto 列）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 取第 `index` 条轨道。
    #[must_use]
    pub fn get(&self, index: usize) -> GridTrackSize {
        self.items.get(index).copied().unwrap_or(GridTrackSize::Auto)
    }
}

impl Default for GridTracks {
    fn default() -> Self {
        Self {
            items: [GridTrackSize::Auto; Self::MAX],
            len: 0,
        }
    }
}

impl PartialEq for GridTracks {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.items[..self.len] == other.items[..other.len]
    }
}

/// Grid 子项在自动放置时的跨度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridItem {
    /// 跨列数（至少 1）。
    pub column_span: u16,
    /// 跨行数（至少 1）。
    pub row_span: u16,
}

impl Default for GridItem {
    fn default() -> Self {
        Self {
            column_span: 1,
            row_span: 1,
        }
    }
}

/// 主轴方向。默认 `Column`（与 Taitank 一致，不是 CSS 的 `row`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    /// 水平，起点在左。
    Row,
    /// 水平，起点在右。
    RowReverse,
    /// 垂直，起点在上。
    #[default]
    Column,
    /// 垂直，起点在下。
    ColumnReverse,
}

impl FlexDirection {
    /// 主轴是否为水平方向。
    #[must_use]
    pub fn is_row(self) -> bool {
        matches!(self, Self::Row | Self::RowReverse)
    }
}

/// 换行策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexWrap {
    /// 不换行。
    #[default]
    NoWrap,
    /// 换行。
    Wrap,
    /// 反向换行。
    WrapReverse,
}

/// 定位类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PositionType {
    /// 参与 flex 流。
    #[default]
    Relative,
    /// 脱离流，按 `inset` 定位。
    Absolute,
}

/// 交叉轴对齐（容器的 `align_items`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignItems {
    /// 由引擎默认（Stretch）决定。
    #[default]
    Auto,
    /// 起始边。
    Start,
    /// 结束边。
    End,
    /// 居中。
    Center,
    /// 拉满。
    Stretch,
    /// 基线（引擎未实现，退化为 Start）。
    Baseline,
}

/// 单个子项的交叉轴对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignSelf {
    /// 跟随容器。
    #[default]
    Auto,
    /// 起始边。
    Start,
    /// 结束边。
    End,
    /// 居中。
    Center,
    /// 拉满。
    Stretch,
    /// 基线（引擎未实现）。
    Baseline,
}

/// 多行时的行间对齐（`flex_wrap != NoWrap` 时生效）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignContent {
    /// 由引擎默认（Stretch）决定。
    #[default]
    Auto,
    /// 起始边。
    Start,
    /// 结束边。
    End,
    /// 居中。
    Center,
    /// 拉满。
    Stretch,
    /// 行间等距，两端贴边。
    SpaceBetween,
    /// 行两侧留等距空白。
    SpaceAround,
    /// 基线（引擎未实现）。
    Baseline,
}

/// 主轴分配。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JustifyContent {
    /// 起始边。
    #[default]
    Start,
    /// 结束边。
    End,
    /// 居中。
    Center,
    /// 项间等距，两端贴边。
    SpaceBetween,
    /// 项两侧留等距空白。
    SpaceAround,
    /// 项两侧留等距空白（含两端）。
    SpaceEvenly,
}

/// 参与布局的字段。改动其中任一字段都要重排。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutStyle {
    /// display 类型。
    pub display: Display,
    /// 主轴方向。
    pub direction: FlexDirection,
    /// 换行策略。
    pub wrap: FlexWrap,
    /// 定位类型。
    pub position: PositionType,
    /// 绝对定位的四边偏移（`position: Absolute` 时生效）。
    pub inset: Edges,
    /// flex 放大系数。
    pub flex_grow: f64,
    /// flex 收缩系数（默认 1.0，与 CSS 的 0 不同）。
    pub flex_shrink: f64,
    /// flex 基准尺寸。
    pub flex_basis: Length,
    /// 宽。
    pub width: Length,
    /// 高。
    pub height: Length,
    /// 最小宽。
    pub min_width: Length,
    /// 最小高。
    pub min_height: Length,
    /// 最大宽。
    pub max_width: Length,
    /// 最大高。
    pub max_height: Length,
    /// 是否填满视口（**只对主树根生效**）。
    ///
    /// 根节点没有父容器，主轴（高度）默认按内容尺寸求解，窗口变大时不会跟着长；
    /// 打开这个开关后，布局把视口的可用空间写成根的确定尺寸，于是
    /// "根撑满窗口 + 子项 `grow` 分剩余空间"成为常规写法。
    pub fill_viewport: bool,
    /// 内边距。
    pub padding: Edges,
    /// 外边距。
    pub margin: Edges,
    /// 边框厚度（计入盒子尺寸，不单独绘制）。
    pub border: Edges,
    /// 主轴间隙（`width`/`height` 分别对应行内与行间）。
    /// Grid 下 `width` 是列间距，`height` 是行间距。
    pub gap: Size,
    /// Grid 列轨道；仅在 `display == Grid` 时生效。
    pub grid_columns: GridTracks,
    /// Grid 子项跨度；仅在父节点 `display == Grid` 时生效。
    pub grid_item: GridItem,
    /// 交叉轴对齐。
    pub align_items: AlignItems,
    /// 自身交叉轴对齐。
    pub align_self: AlignSelf,
    /// 多行对齐。
    pub align_content: AlignContent,
    /// 主轴分配。
    pub justify_content: JustifyContent,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            display: Display::Flex,
            direction: FlexDirection::Column,
            wrap: FlexWrap::NoWrap,
            position: PositionType::Relative,
            inset: Edges::ZERO,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Length::Auto,
            width: Length::Auto,
            height: Length::Auto,
            min_width: Length::Auto,
            min_height: Length::Auto,
            max_width: Length::Auto,
            max_height: Length::Auto,
            fill_viewport: false,
            padding: Edges::ZERO,
            margin: Edges::ZERO,
            border: Edges::ZERO,
            gap: Size::ZERO,
            grid_columns: GridTracks::default(),
            grid_item: GridItem::default(),
            align_items: AlignItems::Auto,
            align_self: AlignSelf::Auto,
            align_content: AlignContent::Auto,
            justify_content: JustifyContent::Start,
        }
    }
}

impl LayoutStyle {
    /// 扣掉边框与内边距后的内容盒尺寸。
    ///
    /// 绘制裁剪、输入框的滚动上限、插入符滚入视野都用这一份口径，
    /// 否则"算宽度"和"画内容"各写一遍，边框一改就错位。
    #[must_use]
    pub fn content_size(&self, bounds: Rect) -> Size {
        Size::new(
            (bounds.width() - self.border.left - self.border.right - self.padding.left - self.padding.right).max(0.0),
            (bounds.height() - self.border.top - self.border.bottom - self.padding.top - self.padding.bottom).max(0.0),
        )
    }
}

/// 文本在节点内的水平对齐方式（绘制期生效，不参与布局）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    /// 起始边（默认）。
    #[default]
    Start,
    /// 水平居中（按排版结果宽度偏移）。
    Center,
}

/// 文本在节点内的**垂直**对齐基准（绘制期生效，不参与布局）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextVerticalAnchor {
    /// 以行盒（`line_height`）中心对齐节点盒中心（默认）。
    #[default]
    Box,
    /// 以排版结果的 **cap 盒**（`baseline - cap_height .. baseline`）中心对齐节点盒中心。
    ///
    /// `cap_height` 是字体级常量，不会随文本内容变化；对数字 / 大写 / CJK 的视觉居中
    /// 明显优于行盒中心。缺失时 `TextLayout::cap_bounds()` 会退回 logical bounds。
    Cap,
}

/// 单层 CSS `box-shadow` 的纯值描述（逻辑像素 + 非预乘颜色）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    /// 水平偏移（正 = 右）。
    pub dx: f64,
    /// 垂直偏移（正 = 下）。
    pub dy: f64,
    /// CSS blur 半径（高斯标准差 σ = blur / 2）。
    pub blur: f64,
    /// 扩张半径（正值扩大阴影轮廓）。
    pub spread: f64,
    /// 阴影颜色（alpha 即不透明度）。
    pub color: Color,
}

impl ShadowLayer {
    /// 构造一层阴影。
    #[must_use]
    pub const fn new(dx: f64, dy: f64, blur: f64, spread: f64, color: Color) -> Self {
        Self {
            dx,
            dy,
            blur,
            spread,
            color,
        }
    }

    /// 单层可见范围（`3σ + |offset| + spread`）。
    #[must_use]
    pub fn reach(self) -> f64 {
        self.blur.max(0.0) * 1.5 + self.dx.abs().max(self.dy.abs()) + self.spread
    }
}

/// 最多 3 层的阴影声明；TDesign `--td-shadow-1/2/3` 都是三层。
///
/// 固定容量让本类型保持 `Copy`，从而 `VisualStyle` 与 token 表都能按值复制。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSpec {
    layers: [ShadowLayer; 3],
    len: usize,
}

impl ShadowSpec {
    /// 空阴影（不绘制）。
    pub const NONE: Self = Self {
        layers: [
            ShadowLayer::new(0.0, 0.0, 0.0, 0.0, Color::TRANSPARENT),
            ShadowLayer::new(0.0, 0.0, 0.0, 0.0, Color::TRANSPARENT),
            ShadowLayer::new(0.0, 0.0, 0.0, 0.0, Color::TRANSPARENT),
        ],
        len: 0,
    };

    /// 构造单层阴影（spread = 0），保持旧调用兼容。
    #[must_use]
    pub const fn new(dx: f64, dy: f64, blur: f64, color: Color) -> Self {
        Self::layer(ShadowLayer::new(dx, dy, blur, 0.0, color))
    }

    /// 构造单层阴影。
    #[must_use]
    pub const fn layer(layer: ShadowLayer) -> Self {
        Self {
            layers: [layer, layer, layer],
            len: 1,
        }
    }

    /// 从 0..=3 层构造阴影；更多层会被截断（契约上限）。
    #[must_use]
    pub fn from_layers(layers: &[ShadowLayer]) -> Self {
        let mut out = Self::NONE;
        for (slot, layer) in out.layers.iter_mut().zip(layers.iter().take(3)) {
            *slot = *layer;
            out.len += 1;
        }
        out
    }

    /// 所有层，绘制顺序与声明顺序一致。
    #[must_use]
    pub fn layers(&self) -> &[ShadowLayer] {
        &self.layers[..self.len]
    }

    /// 所有层的最大可见范围。
    #[must_use]
    pub fn reach(self) -> f64 {
        self.layers()
            .iter()
            .fold(0.0_f64, |max, layer| max.max(layer.reach()))
            .max(0.0)
    }
}

/// 缓动函数枚举；对应 TDesign 动画规范。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionEasing {
    /// 线性。
    Linear,
    /// ease-in：cubic-bezier(0.42, 0, 1, 1)。
    EaseIn,
    /// ease-out：cubic-bezier(0, 0, 0.58, 1)。
    #[default]
    EaseOut,
    /// ease-in-out：cubic-bezier(0.38, 0, 0.24, 1)（TDesign 主力）。
    EaseInOut,
}

impl TransitionEasing {
    /// 给定 0..=1 线性时间，返回插值系数。
    pub fn factor(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
        }
    }
}

/// 视觉字段。改动只登记脏矩形，不触发布局。
#[derive(Debug, Clone, PartialEq)]
pub struct VisualStyle {
    /// 背景色（`Color::TRANSPARENT` 表示不画）。
    pub background: Color,
    /// 边框色。
    pub border_color: Color,
    /// 虚线边框的段长（逻辑像素）；`None` = 实线。
    ///
    /// 只有 `layout.border` 宽度 > 0 且 `border_color` 非透明时才参与绘制。
    /// TDesign 的 `variant: dashed` 用它画虚框按钮。
    pub border_dash: Option<f64>,
    /// 四角圆角。
    pub corner_radius: Corners,
    /// 聚焦外发光颜色；`None` 表示不画。
    ///
    /// 纯声明字段：控件在获得焦点时写入、失去焦点时清除，绘制层无条件照此绘制。
    /// 绘制层不认识"焦点"这个运行时事实，也不替控件推断是否该画。
    pub focus_ring: Option<Color>,
    /// 聚焦外发光线宽（逻辑像素）。
    pub focus_ring_width: f64,
    /// 阴影；`None` 表示不画。
    pub shadow: Option<ShadowSpec>,
    /// 仿射变换（原点为节点布局盒左上角）；只影响绘制与命中，不影响布局。
    pub transform: Affine,
    /// 前景 / 文字色。
    pub color: Color,
    /// 文字色是否继承父节点当前写入的颜色。
    ///
    /// 开着的节点忽略自己的 `color`，改取直接父节点的 `color`——这是"按钮文字跟着
    /// hover 变"的唯一通路：文字是子节点，视觉状态由父 Widget 持有，父级换色时
    /// 只需写自己一份，子节点不必逐个跟着改。
    pub inherit_color: bool,
    /// 整体透明度（0..=1）。
    pub opacity: f64,
    /// 同级绘制序覆盖（不是全局 z）。
    pub z_index: i32,
    /// 文本对齐（只影响该节点自己的文本绘制）。
    pub text_align: TextAlign,
    /// 文本垂直对齐基准（只影响该节点自己的文本绘制）。
    pub text_vertical_anchor: TextVerticalAnchor,
    /// 命中策略。
    pub pointer_events: PointerEvents,
    /// 指针形状。
    pub cursor: Cursor,
    /// 视觉过渡动画时长（秒）；`0.0` 表示无过渡。
    ///
    /// 写入侧声明"这次视觉变化应产生过渡"，Runtime 在 `set_visual` 拦截层消费，
    /// 自动注册 Transition 并在后续帧插值。
    pub transition_duration: f64,
    /// 过渡缓动函数。
    pub transition_easing: TransitionEasing,
}

impl Default for VisualStyle {
    fn default() -> Self {
        Self {
            background: Color::TRANSPARENT,
            border_color: Color::TRANSPARENT,
            border_dash: None,
            text_align: TextAlign::Start,
            text_vertical_anchor: TextVerticalAnchor::Box,
            corner_radius: Corners::ZERO,
            focus_ring: None,
            focus_ring_width: 2.0,
            shadow: None,
            transform: Affine::IDENTITY,
            // 文本默认黑色：UI 的底色通常是浅色，默认白色会让文字直接隐形
            // （`visual` 的 `TextStyle` 也是黑色系默认）。
            color: Color::BLACK,
            inherit_color: false,
            opacity: 1.0,
            z_index: 0,
            pointer_events: PointerEvents::Auto,
            cursor: Cursor::Default,
            transition_duration: 0.0,
            transition_easing: TransitionEasing::default(),
        }
    }
}

impl VisualStyle {
    /// 绘制用的透明度：写入侧约束为 `0..=1`，这里做唯一一次钳制。
    #[must_use]
    pub fn paint_opacity(&self) -> f64 {
        self.opacity.clamp(0.0, 1.0)
    }

    /// 让文字色跟随父节点按交互态解析出的颜色。
    ///
    /// 打开后这个节点自己的 `color` 不再参与绘制，只把父节点的颜色往下传。
    #[must_use]
    pub fn inherit_color(mut self, inherit: bool) -> Self {
        self.inherit_color = inherit;
        self
    }

    /// 两个 VisualStyle 之间是否有可插值字段的差异。
    ///
    /// 用于 `set_visual` 拦截层判断是否值得注册 Transition。
    /// transition_duration 本身不参与这个判断。
    #[must_use]
    pub fn has_interpolatable_diff(&self, other: &VisualStyle) -> bool {
        (
            self.background,
            self.border_color,
            self.border_dash,
            self.corner_radius,
            self.color,
            self.opacity,
        ) != (
            other.background,
            other.border_color,
            other.border_dash,
            other.corner_radius,
            other.color,
            other.opacity,
        )
    }
}

/// 单个节点的活跃过渡动画。
#[derive(Debug, Clone)]
pub struct Transition {
    /// 起始视觉状态（不含 transition 字段，插值时用 end 的 duration/easing）。
    pub start: VisualStyle,
    /// 目标视觉状态（控件写入的"终点"）。
    pub end: VisualStyle,
    /// 已流逝秒数。
    pub elapsed: f64,
}

impl Transition {
    /// 给定 dt（秒），推进过渡。
    ///
    /// 返回 `None` 表示过渡已结束（调用者应直接写入 end 并清除 Transition）；
    /// 返回 `Some(interpolated)` 表示这一帧的插值结果，调用者应写入它并继续注册下一次 wake。
    #[must_use]
    pub fn tick(&mut self, dt: f64) -> Option<VisualStyle> {
        let duration = self.end.transition_duration.max(0.001);
        self.elapsed += dt;
        let t = self.elapsed / duration;
        if t >= 1.0 {
            return None;
        }
        let factor = self.end.transition_easing.factor(t);
        Some(interpolate_visual(&self.start, &self.end, factor))
    }

    /// 正在进行的过渡被新的 `set_visual` 打断：把当前帧的插值结果当作新起点，
    /// 新目标态作为新终点，时长重置。
    pub fn retarget(&mut self, new_end: VisualStyle) {
        // 把当前帧快照算出来作为新 start
        let duration = self.end.transition_duration.max(0.001);
        let factor = self.end.transition_easing.factor((self.elapsed / duration).min(1.0));
        let current = interpolate_visual(&self.start, &self.end, factor);
        self.start = current;
        self.end = new_end;
        self.elapsed = 0.0;
    }
}

/// 在两个 VisualStyle 之间按 factor 线性插值可插值字段。
fn interpolate_visual(a: &VisualStyle, b: &VisualStyle, factor: f64) -> VisualStyle {
    let f = factor.clamp(0.0, 1.0);
    VisualStyle {
        background: lerp_color(a.background, b.background, f),
        border_color: lerp_color(a.border_color, b.border_color, f),
        border_dash: match (a.border_dash, b.border_dash) {
            (Some(x), Some(y)) => Some(x + (y - x) * f),
            _ => b.border_dash,
        },
        corner_radius: lerp_corners(a.corner_radius, b.corner_radius, f),
        focus_ring: b.focus_ring, // 不插值 focus_ring（出现/消失直接切）
        focus_ring_width: b.focus_ring_width,
        shadow: b.shadow,       // 不插值 shadow（结构复杂且高频插值收益低）
        transform: b.transform, // 不插值仿射变换（高频开销高）
        color: lerp_color(a.color, b.color, f),
        inherit_color: b.inherit_color,
        opacity: a.opacity + (b.opacity - a.opacity) * f,
        z_index: b.z_index,
        text_align: b.text_align,
        text_vertical_anchor: b.text_vertical_anchor,
        pointer_events: b.pointer_events,
        cursor: b.cursor,
        transition_duration: b.transition_duration, // 由 end 接管
        transition_easing: b.transition_easing,
    }
}

fn lerp_color(a: Color, b: Color, f: f64) -> Color {
    let a = [a.r as f64, a.g as f64, a.b as f64, a.a as f64];
    let b = [b.r as f64, b.g as f64, b.b as f64, b.a as f64];
    let out: [u8; 4] = std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * f).round().clamp(0.0, 255.0) as u8);
    Color::new(out[0], out[1], out[2], out[3])
}

fn lerp_corners(a: Corners, b: Corners, f: f64) -> Corners {
    Corners::new(
        a.top_left + (b.top_left - a.top_left) * f,
        a.top_right + (b.top_right - a.top_right) * f,
        a.bottom_right + (b.bottom_right - a.bottom_right) * f,
        a.bottom_left + (b.bottom_left - a.bottom_left) * f,
    )
}

/// 一个节点的完整样式。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    /// 布局字段。
    pub layout: LayoutStyle,
    /// 视觉字段。
    pub visual: VisualStyle,
}

impl Style {
    /// 组合只读视图（零成本，`Copy`）。
    ///
    /// 写入侧已拆成 `set_layout` / `set_visual` 两条通道；需要同时读两者的地方
    /// （失效分类、绘制外扩、变换）用这个视图，避免再引入一个「完整样式」的写入单位。
    #[must_use]
    pub fn as_ref(&self) -> StyleRef<'_> {
        StyleRef {
            layout: &self.layout,
            visual: &self.visual,
        }
    }

    /// 链式设置宽（builder 风格的便捷方法，不改变字段语义）。
    #[must_use]
    pub fn with_width(mut self, width: Length) -> Self {
        self.layout.width = width;
        self
    }

    /// 链式设置高。
    #[must_use]
    pub fn with_height(mut self, height: Length) -> Self {
        self.layout.height = height;
        self
    }

    /// 链式设置内边距。
    #[must_use]
    pub fn with_padding(mut self, padding: Edges) -> Self {
        self.layout.padding = padding;
        self
    }
}

/// 一个节点的组合只读视图：布局属性 + 视觉属性。
///
/// 存在理由是**读取**：失效分类要同时看两个通道，绘制外扩与变换也要；写入则必须
/// 走 `Dom::set_layout` / `Dom::set_visual`，不能整份覆盖。
#[derive(Debug, Clone, Copy)]
pub struct StyleRef<'a> {
    /// 布局属性。
    pub layout: &'a LayoutStyle,
    /// 视觉属性。
    pub visual: &'a VisualStyle,
}

impl<'a> StyleRef<'a> {
    /// 布局字段是否与 `other` 不同（决定要不要重排）。
    #[must_use]
    pub fn layout_fields_changed(&self, other: Self) -> bool {
        self.layout != other.layout
    }

    /// 视觉字段是否与 `other` 不同（决定要不要标脏矩形）。
    #[must_use]
    pub fn visual_fields_changed(&self, other: Self) -> bool {
        self.visual != other.visual
    }

    /// 是否完全不渲染（`display: none` 或完全透明）。
    #[must_use]
    pub fn is_invisible(&self) -> bool {
        self.layout.display == Display::None || self.visual.opacity <= 0.0
    }

    /// 绘制可能覆盖的矩形：布局盒 + 聚焦环 + 阴影。
    ///
    /// 损伤、剔除都必须用它，否则外发光/阴影会在状态变化或被裁掉时留下残影。
    #[must_use]
    pub fn paint_bounds(&self, rect: Rect) -> Rect {
        self.paint_bounds_with(rect, Point::new(rect.min_x(), rect.min_y()))
    }

    /// 与 [`Self::paint_bounds`] 相同，但变换原点由调用方给出。
    ///
    /// 滑块的把手会把矩形向外扩；变换仍必须围绕**布局盒**原点，而不是扩后的原点。
    pub fn paint_bounds_with(&self, rect: Rect, origin: Point) -> Rect {
        let mut out = rect;
        if self.visual.focus_ring.is_some() {
            out = out.inflate(
                self.visual.focus_ring_width.max(0.0),
                self.visual.focus_ring_width.max(0.0),
            );
        }
        if let Some(shadow) = self.visual.shadow {
            out = out.inflate(shadow.reach(), shadow.reach());
        }
        if let Some(matrix) = self.transform_matrix(origin) {
            out = matrix.transform_rect_bbox(out);
        }
        out
    }

    /// 本节点的局部变换矩阵（变换原点 = 布局盒左上角，等价 CSS `transform-origin: 0 0`）。
    ///
    /// 恒等变换返回 `None`。绘制、命中与"世界 → 局部"反算必须共用这一份约定，
    /// 不要各自写 `around(transform, origin)`，否则坐标空间会悄悄不一致。
    #[must_use]
    pub fn transform_matrix(&self, origin: Point) -> Option<Affine> {
        (!is_identity(&self.visual.transform)).then(|| around(self.visual.transform, origin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_defaults_to_auto_and_maps_to_nan() {
        assert_eq!(Length::default(), Length::Auto);
        assert!(!Length::Auto.is_defined());
        assert!(Length::Auto.resolve().is_nan());
        assert_eq!(Length::px(12.0).resolve(), 12.0);
    }

    #[test]
    fn non_finite_px_is_treated_as_undefined() {
        assert!(!Length::px(f64::NAN).is_defined());
        assert!(!Length::px(f64::INFINITY).is_defined());
        assert_eq!(Length::px(f64::NAN).unwrap_or(7.0), 7.0);
        assert_eq!(Length::px(f64::NAN), Length::Auto, "所有未定义长度相等");
        assert_eq!(Length::px(f64::INFINITY), Length::Auto);
        assert!(Length::px(f64::INFINITY).resolve().is_nan(), "INF 不得进入布局引擎");
        assert_eq!(Length::px(8.0), Length::px(8.0));
        assert_ne!(Length::px(8.0), Length::px(9.0));
    }

    #[test]
    fn layout_defaults_match_taitank() {
        let l = LayoutStyle::default();
        assert_eq!(
            l.direction,
            FlexDirection::Column,
            "Taitank 默认 Column，不是 CSS 的 row"
        );
        assert_eq!(l.flex_shrink, 1.0);
        assert_eq!(l.display, Display::Flex);
    }

    #[test]
    fn layout_change_is_detected_only_for_layout_fields() {
        let base = Style::default();

        let mut moved = base.clone();
        moved.layout.width = Length::px(10.0);
        assert!(moved.as_ref().layout_fields_changed(base.as_ref()));
        assert!(!moved.as_ref().visual_fields_changed(base.as_ref()));

        let mut recolored = base.clone();
        recolored.visual.background = Color::rgb(1, 2, 3);
        assert!(!recolored.as_ref().layout_fields_changed(base.as_ref()));
        assert!(recolored.as_ref().visual_fields_changed(base.as_ref()));
    }

    #[test]
    fn opacity_is_visual_only() {
        let base = Style::default();

        let mut faded = base.clone();
        faded.visual.opacity = 0.5;
        assert!(!faded.as_ref().layout_fields_changed(base.as_ref()));
        assert!(faded.as_ref().visual_fields_changed(base.as_ref()));
    }

    #[test]
    fn inherit_color_is_visual_only_and_off_by_default() {
        let base = Style::default();
        assert!(!base.visual.inherit_color, "默认不继承");

        let mut inherited = base.clone();
        inherited.visual = inherited.visual.inherit_color(true);
        assert!(inherited.visual.inherit_color);
        assert!(
            !inherited.as_ref().layout_fields_changed(base.as_ref()),
            "继承不是布局属性"
        );
        assert!(
            inherited.as_ref().visual_fields_changed(base.as_ref()),
            "但它必须触发重画"
        );
    }

    #[test]
    fn identical_style_reports_no_change() {
        let style = Style::default();
        let copy = style.clone();
        assert!(!style.as_ref().layout_fields_changed(copy.as_ref()));
        assert!(!style.as_ref().visual_fields_changed(copy.as_ref()));
    }

    #[test]
    fn paint_opacity_is_clamped() {
        let mut visual = VisualStyle {
            opacity: 3.0,
            ..VisualStyle::default()
        };
        assert_eq!(visual.paint_opacity(), 1.0);
        visual.opacity = -2.0;
        assert_eq!(visual.paint_opacity(), 0.0);
        visual.opacity = 0.5;
        assert_eq!(visual.paint_opacity(), 0.5);
    }

    #[test]
    fn invisibility_covers_display_none_and_zero_opacity() {
        let mut s = Style::default();
        assert!(!s.as_ref().is_invisible());
        s.visual.opacity = 0.0;
        assert!(s.as_ref().is_invisible());
        s.visual.opacity = 1.0;
        s.layout.display = Display::None;
        assert!(s.as_ref().is_invisible());
    }
}
