//! 节点数据：**渲染与行为需要的全部声明值**，不含身份与样式。
//!
//! `NodeData` 是 DOM 层的数据真源；上一版 `Decl`（带 key + style 的视图值）在
//! 迁移期只是它的构造来源，P3 删除 `ViewTree` 后控件直接构造 `NodeData`。
//!
//! 身份（`Element` / `WidgetId` / 过渡期的 `Element`）与样式（`Style`）都不在这里：
//! 它们分别是句柄与可独立写入的属性组。

use std::sync::Arc;

use crate::geom::{Color, Point, Rect, Size};

use super::icon::Icon;
use super::image::ImageData;
use super::slider;
use super::style::{FontSpec, StyleRef};

/// 原语种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// 通用容器。
    Div,
    /// 文本叶子。
    Text,
    /// 单行文本输入。
    TextInput,
    /// 滚动容器。
    ScrollView,
    /// 滑块。
    Slider,
    /// 图片。
    Image,
    /// 矢量图标。
    Icon,
}

impl Kind {
    /// 类型标签（协调、快照与调试用）。
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Div => "Div",
            Self::Text => "Text",
            Self::TextInput => "TextInput",
            Self::ScrollView => "ScrollView",
            Self::Slider => "Slider",
            Self::Image => "Image",
            Self::Icon => "Icon",
        }
    }
}

/// 位图在显示盒内的适配方式。
///
/// 与 CSS `object-fit` 同一组语义；终端 / 位图编辑器这类**像素精确**场景用
/// [`ImageFit::Fill`] 让位图与显示盒一一对应，避免二次插值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFit {
    /// 等比缩放并居中，完整放进盒内（默认）。
    #[default]
    Contain,
    /// 等比缩放并居中，铺满盒子（超出部分裁掉）。
    Cover,
    /// 非等比拉伸，正好铺满盒子。
    Fill,
    /// 原始像素尺寸，不缩放（左上对齐）。
    None,
    /// 原始像素尺寸平铺。
    Tile,
}

/// 位图需要缩放时的重采样质量。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageQuality {
    /// 最近邻：块状、最快，适合像素画 / 二维码。
    Nearest,
    /// 双线性（默认）：平滑且便宜。
    #[default]
    Bilinear,
    /// 双三次：放大时边缘更锐利，缩小时先做预滤波。
    Bicubic,
}

/// 滚动方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxis {
    /// 垂直。
    #[default]
    Vertical,
    /// 水平。
    Horizontal,
}

/// 滚动条可见性策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollbarVisibility {
    /// 内容放不下时才出现（默认）。
    #[default]
    Auto,
    /// 始终占位并绘制（内容放得下时滑块撑满轨道）。
    Always,
    /// 不绘制，也不参与命中。
    Hidden,
}

/// 滚动条的声明配置（颜色在构建期按主题 token 解析）。
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollbarDecl {
    /// 厚度（逻辑像素）。
    pub width: f64,
    /// 轨道底色。
    pub track_color: Option<Color>,
    /// 滑块颜色。
    pub thumb_color: Option<Color>,
    /// 可见性策略。
    pub visibility: ScrollbarVisibility,
}

impl Default for ScrollbarDecl {
    fn default() -> Self {
        Self {
            width: 8.0,
            track_color: None,
            thumb_color: None,
            visibility: ScrollbarVisibility::Auto,
        }
    }
}

/// 滑块的外观与取值范围（值本身在状态面，声明里只是初值）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderSpec {
    /// 最小值。
    pub min: f64,
    /// 最大值。
    pub max: f64,
    /// 初值（之后由 `SliderState` 自治）。
    pub value: f64,
    /// 滑块直径（逻辑像素）。
    pub thumb_size: f64,
    /// 已填充部分颜色。
    pub fill_color: Color,
    /// 把手填充色（与填充段区分，便于看出把手位置）。
    pub thumb_color: Color,
    /// 把手描边宽度（逻辑像素）；0 表示不描边。
    pub thumb_border_width: f64,
}

impl SliderSpec {
    /// 规范化后的量程 `(下限, 上限)`：声明写了反向量程时按升序处理，
    /// 避免 `f64::clamp` 在 `min > max` 时 panic。
    #[must_use]
    pub fn range(&self) -> (f64, f64) {
        if self.min <= self.max {
            (self.min, self.max)
        } else {
            (self.max, self.min)
        }
    }
}

impl Default for SliderSpec {
    fn default() -> Self {
        Self {
            min: 0.0,
            max: 1.0,
            value: 0.0,
            thumb_size: 14.0,
            fill_color: Color::TRANSPARENT,
            thumb_color: Color::BLACK,
            thumb_border_width: 0.0,
        }
    }
}

/// 节点数据：按原语分的载荷。**不含 key、不含 style**。
#[derive(Debug, Clone, PartialEq)]
pub enum NodeData {
    /// 容器。
    Div,
    /// 滑块。
    Slider(SliderSpec),
    /// 文本。
    Text {
        /// 内容。
        content: Arc<str>,
        /// 字体整形参数。
        font: FontSpec,
    },
    /// 文本输入。`initial` 是**初值**，之后由 `InputState` 自治。
    TextInput {
        /// 初值。
        initial: Arc<str>,
        /// 占位文本。
        placeholder: Arc<str>,
        /// 字体整形参数。
        font: FontSpec,
        /// 多行模式；`false` 时不接受换行，也不做软换行。
        multiline: bool,
        /// 密码模式：绘制期用圆点掩码，编辑真值仍是原文。
        secure: bool,
        /// 占位色。
        placeholder_color: Option<Color>,
        /// 选区高亮色。
        selection_color: Option<Color>,
        /// 只做键盘捕获：认领焦点与按键，但不自己编辑文字、不画内容和插入符。
        passive: bool,
        /// 聚焦时是否允许平台打开 IME。
        ime: bool,
        /// 右键是否弹出编辑菜单（剪切 / 复制 / 粘贴 / 全选）；开关住 DOM，句柄保持 `Copy`。
        context_menu: bool,
    },
    /// 图片。
    Image {
        /// 已解码位图。
        data: ImageData,
        /// 位图在显示盒内的适配方式。
        fit: ImageFit,
        /// 位图需要缩放时的重采样质量。
        quality: ImageQuality,
    },
    /// 矢量图标。`size` 是没有显式布局宽高时的内在边长。
    Icon {
        /// 图标种类。
        icon: Icon,
        /// 内在边长（逻辑像素）。
        size: f64,
    },
    /// 滚动容器。
    Scroll {
        /// 滚动方向。
        axis: ScrollAxis,
        /// 滚动条配置。
        scrollbar: ScrollbarDecl,
    },
}

impl NodeData {
    /// 原语种类。
    #[must_use]
    pub const fn kind(&self) -> Kind {
        match self {
            Self::Div => Kind::Div,
            Self::Slider(_) => Kind::Slider,
            Self::Text { .. } => Kind::Text,
            Self::TextInput { .. } => Kind::TextInput,
            Self::Image { .. } => Kind::Image,
            Self::Icon { .. } => Kind::Icon,
            Self::Scroll { .. } => Kind::ScrollView,
        }
    }

    /// 绘制可能覆盖的矩形：数据特有的外扩 + 样式里的通用视觉外扩。
    #[must_use]
    pub fn paint_bounds(&self, style: StyleRef<'_>, layout: Rect) -> Rect {
        let origin = Point::new(layout.min_x(), layout.min_y());
        let bounds = match self {
            Self::Slider(spec) => slider::paint_bounds(layout, spec),
            _ => layout,
        };
        style.paint_bounds_with(bounds, origin)
    }

    /// 文本节点的内容与字体（非文本节点返回 `None`）。
    #[must_use]
    pub fn text(&self) -> Option<(&Arc<str>, &FontSpec)> {
        match self {
            Self::Text { content, font } => Some((content, font)),
            _ => None,
        }
    }

    /// 滚动容器的方向与滚动条配置。
    #[must_use]
    pub fn scroll(&self) -> Option<(ScrollAxis, &ScrollbarDecl)> {
        match self {
            Self::Scroll { axis, scrollbar } => Some((*axis, scrollbar)),
            _ => None,
        }
    }

    /// 图片节点的载荷。
    #[must_use]
    pub fn image(&self) -> Option<(&ImageData, ImageFit, ImageQuality)> {
        match self {
            Self::Image { data, fit, quality } => Some((data, *fit, *quality)),
            _ => None,
        }
    }

    /// 图标节点的载荷。
    #[must_use]
    pub fn icon(&self) -> Option<(Icon, f64)> {
        match self {
            Self::Icon { icon, size } => Some((*icon, *size)),
            _ => None,
        }
    }

    /// 没有固有尺寸数据的节点按 0 处理（布局引擎的 `auto` 兜底）。
    #[must_use]
    pub fn intrinsic_size(&self) -> Size {
        match self {
            Self::Image { data, .. } => Size::new(f64::from(data.width), f64::from(data.height)),
            Self::Icon { size, .. } => Size::new(*size, *size),
            _ => Size::ZERO,
        }
    }
}
