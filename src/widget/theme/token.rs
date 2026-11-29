//! token 类型表：语义枚举 + `--td-*` 变量名 + 取值容器。
//!
//! 这里只有**纯值**：不含默认配色（见 `palette.rs`）也不含取值接口（见 `theme.rs`）。

use std::collections::BTreeMap;

use crate::dom::ShadowSpec;
use crate::geom::Color;

/// 控件配色档位（组件层 token 的索引）。
///
/// 按钮 / 标签 / 进度条共用同一套档位，不再各自定义一份同义枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ControlTone {
    /// 中性灰（走背景 / 边框 / 正文语义 token）。
    #[default]
    Default,
    /// 品牌色。
    Primary,
    /// 危险 / 错误。
    Danger,
    /// 成功。
    Success,
    /// 警告。
    Warning,
}

/// 组件层 token：一个档位在各交互态下的**具体颜色**。
///
/// 由 [`UiTheme::tone`] 从语义 token 一次解析出来；字段全是 `Color`，调用方不需要
/// `Option` 兜底或 `unwrap_or` 退化。中性档与功能色档的差异只在这一个函数里。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToneColors {
    /// 实底背景。
    pub fill: Color,
    /// 实底 hover。
    pub fill_hover: Color,
    /// 实底按下。
    pub fill_active: Color,
    /// 实底禁用。
    pub fill_disabled: Color,
    /// 实底上的文字。
    pub on_fill: Color,
    /// 强调色（描边 / 强调文字）。
    pub accent: Color,
    /// 强调色 hover。
    pub accent_hover: Color,
    /// 强调色按下。
    pub accent_active: Color,
    /// 浅底（选中行 / light 标签）。
    pub light: Color,
    /// 浅底上的文字。
    pub on_light: Color,
    /// 描边色。
    pub outline: Color,
    /// 文字按钮前景。
    pub text: Color,
    /// 文字按钮 hover 前景。
    pub text_hover: Color,
    /// 文字按钮按下前景。
    pub text_active: Color,
}

/// 主题模式（只影响取值，不影响控件逻辑）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    /// 浅色（TDesign `theme-mode="light"`）。
    #[default]
    Light,
    /// 深色（TDesign `theme-mode="dark"`）。
    Dark,
}

/// 功能色族（`--td-{brand,warning,error,success}-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// 品牌色。
    Brand,
    /// 警告色。
    Warning,
    /// 错误色。
    Error,
    /// 成功色。
    Success,
}

impl Family {
    /// CSS 变量里的族名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Brand => "brand",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Success => "success",
        }
    }
}

/// 原色阶族（含 14 级灰）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ramp {
    /// 品牌色阶。
    Brand,
    /// 警告色阶。
    Warning,
    /// 错误色阶。
    Error,
    /// 成功色阶。
    Success,
    /// 灰阶。
    Gray,
}

impl Ramp {
    /// CSS 变量里的族名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Brand => "brand",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Success => "success",
            Self::Gray => "gray",
        }
    }

    /// 该色阶的档位数（灰阶 14，其余 10）。
    #[must_use]
    pub const fn levels(self) -> u8 {
        match self {
            Self::Gray => 14,
            _ => 10,
        }
    }
}

/// 功能色的派生档位（TDesign 的统一状态规则）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shade {
    /// 基准（`--td-brand-color`）。
    Base,
    /// hover（基准 − 1）。
    Hover,
    /// focus（第 2 级）。
    Focus,
    /// 按下（基准 + 1）。
    Active,
    /// 禁用（第 3 级）。
    Disabled,
    /// 浅色选中（第 1 级）。
    Light,
    /// 浅色选中 hover（第 2 级）。
    LightHover,
}

impl Shade {
    /// CSS 变量名后缀。
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Base => "",
            Self::Hover => "-hover",
            Self::Focus => "-focus",
            Self::Active => "-active",
            Self::Disabled => "-disabled",
            Self::Light => "-light",
            Self::LightHover => "-light-hover",
        }
    }
}

/// 背景色 token。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BgToken {
    /// 页面底色。
    Page,
    /// 容器底色。
    Container,
    /// 容器 hover。
    ContainerHover,
    /// 容器按下。
    ContainerActive,
    /// 次级容器。
    SecondaryContainer,
    /// 组件底色。
    Component,
    /// 组件 hover。
    ComponentHover,
    /// 组件按下。
    ComponentActive,
    /// 次级组件底色。
    SecondaryComponent,
    /// 组件禁用底色。
    ComponentDisabled,
    /// 特殊组件底色（浅色白、深色透明）。
    SpecialComponent,
}

impl BgToken {
    /// CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Page => "--td-bg-color-page",
            Self::Container => "--td-bg-color-container",
            Self::ContainerHover => "--td-bg-color-container-hover",
            Self::ContainerActive => "--td-bg-color-container-active",
            Self::SecondaryContainer => "--td-bg-color-secondarycontainer",
            Self::Component => "--td-bg-color-component",
            Self::ComponentHover => "--td-bg-color-component-hover",
            Self::ComponentActive => "--td-bg-color-component-active",
            Self::SecondaryComponent => "--td-bg-color-secondarycomponent",
            Self::ComponentDisabled => "--td-bg-color-component-disabled",
            Self::SpecialComponent => "--td-bg-color-specialcomponent",
        }
    }
}

/// 文字色 token。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextToken {
    /// 主要文字。
    Primary,
    /// 次要文字。
    Secondary,
    /// 占位符 / 说明。
    Placeholder,
    /// 禁用文字。
    Disabled,
    /// 反色文字。
    Anti,
    /// 品牌文字。
    Brand,
    /// 链接文字。
    Link,
}

impl TextToken {
    /// CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Primary => "--td-text-color-primary",
            Self::Secondary => "--td-text-color-secondary",
            Self::Placeholder => "--td-text-color-placeholder",
            Self::Disabled => "--td-text-color-disabled",
            Self::Anti => "--td-text-color-anti",
            Self::Brand => "--td-text-color-brand",
            Self::Link => "--td-text-color-link",
        }
    }
}

/// 边框 / 描边 token。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BorderToken {
    /// 一级分割线。
    Level1,
    /// 二级边框。
    Level2,
    /// 组件描边。
    Stroke,
    /// 组件边框。
    Component,
}

impl BorderToken {
    /// CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Level1 => "--td-border-level-1-color",
            Self::Level2 => "--td-border-level-2-color",
            Self::Stroke => "--td-component-stroke",
            Self::Component => "--td-component-border",
        }
    }
}

/// TDesign 三层投影 token（基础 / 中层 / 上层）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ShadowToken {
    /// 基础投影：表格、普通下层组件。
    #[default]
    One,
    /// 中层投影：下拉菜单、气泡确认框、选择器。
    Two,
    /// 上层投影：全局提示、消息通知、对话框。
    Three,
}

impl ShadowToken {
    /// TDesign CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::One => "--td-shadow-1",
            Self::Two => "--td-shadow-2",
            Self::Three => "--td-shadow-3",
        }
    }
}

/// 其它颜色 token（遮罩、滚动条）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MiscToken {
    /// 弹出遮罩。
    MaskActive,
    /// 禁用遮罩。
    MaskDisabled,
    /// 滚动条滑块。
    Scrollbar,
    /// 滚动条滑块 hover。
    ScrollbarHover,
    /// 滚动条轨道。
    ScrollTrack,
}

impl MiscToken {
    /// CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::MaskActive => "--td-mask-active",
            Self::MaskDisabled => "--td-mask-disabled",
            Self::Scrollbar => "--td-scrollbar-color",
            Self::ScrollbarHover => "--td-scrollbar-hover-color",
            Self::ScrollTrack => "--td-scroll-track-color",
        }
    }
}

/// 颜色 token。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorToken {
    /// 原色阶第 `level` 级（1 基）。
    Ramp(Ramp, u8),
    /// 功能色的某个状态档位。
    Functional(Family, Shade),
    /// 背景色。
    Bg(BgToken),
    /// 文字色。
    Text(TextToken),
    /// 边框色。
    Border(BorderToken),
    /// 其它。
    Misc(MiscToken),
}

impl ColorToken {
    /// TDesign CSS 变量名；越界档位会被夹到合法范围。
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Ramp(ramp, level) => {
                let level = level.clamp(1, ramp.levels());
                format!("--td-{}-color-{level}", ramp.name())
            }
            Self::Functional(family, shade) => {
                format!("--td-{}-color{}", family.name(), shade.suffix())
            }
            Self::Bg(token) => token.name().to_owned(),
            Self::Text(token) => token.name().to_owned(),
            Self::Border(token) => token.name().to_owned(),
            Self::Misc(token) => token.name().to_owned(),
        }
    }
}

/// 尺寸 token（`--td-size-*` / `--td-comp-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SizeToken {
    /// 组件高度档位。
    Comp(ControlHeight),
    /// 左右内边距档位。
    PaddingLr(PaddingLr),
    /// 上下内边距档位。
    PaddingTb(PaddingTb),
    /// 基础间距 `@spacer`（8）。
    Spacer,
    /// 半个间距（4）。
    SpacerHalf,
    /// 两倍间距（16）。
    SpacerDouble,
    /// 默认图标尺寸（16）。
    Icon,
}

/// 组件高度档位（`--td-comp-size-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ControlHeight {
    /// 16（极小）。
    Xxxs,
    /// 20。
    Xxs,
    /// 24（小号按钮 / 输入框）。
    Xs,
    /// 28。
    S,
    /// 32（默认按钮 / 输入框）。
    M,
    /// 36。
    L,
    /// 40（大号按钮 / 输入框）。
    Xl,
    /// 48。
    Xxl,
}

impl ControlHeight {
    const fn name(self) -> &'static str {
        match self {
            Self::Xxxs => "--td-comp-size-xxxs",
            Self::Xxs => "--td-comp-size-xxs",
            Self::Xs => "--td-comp-size-xs",
            Self::S => "--td-comp-size-s",
            Self::M => "--td-comp-size-m",
            Self::L => "--td-comp-size-l",
            Self::Xl => "--td-comp-size-xl",
            Self::Xxl => "--td-comp-size-xxl",
        }
    }

    pub(super) const fn value(self) -> f64 {
        match self {
            Self::Xxxs => 16.0,
            Self::Xxs => 20.0,
            Self::Xs => 24.0,
            Self::S => 28.0,
            Self::M => 32.0,
            Self::L => 36.0,
            Self::Xl => 40.0,
            Self::Xxl => 48.0,
        }
    }
}

/// 左右内边距档位（`--td-comp-paddingLR-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PaddingLr {
    /// 2。
    Xxs,
    /// 4。
    Xs,
    /// 8。
    S,
    /// 12。
    M,
    /// 16。
    L,
    /// 24。
    Xl,
    /// 32。
    Xxl,
}

impl PaddingLr {
    const fn name(self) -> &'static str {
        match self {
            Self::Xxs => "--td-comp-paddingLR-xxs",
            Self::Xs => "--td-comp-paddingLR-xs",
            Self::S => "--td-comp-paddingLR-s",
            Self::M => "--td-comp-paddingLR-m",
            Self::L => "--td-comp-paddingLR-l",
            Self::Xl => "--td-comp-paddingLR-xl",
            Self::Xxl => "--td-comp-paddingLR-xxl",
        }
    }

    pub(super) const fn value(self) -> f64 {
        match self {
            Self::Xxs => 2.0,
            Self::Xs => 4.0,
            Self::S => 8.0,
            Self::M => 12.0,
            Self::L => 16.0,
            Self::Xl => 24.0,
            Self::Xxl => 32.0,
        }
    }
}

/// 上下内边距档位（`--td-comp-paddingTB-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PaddingTb {
    /// 2。
    Xxs,
    /// 4。
    Xs,
    /// 8。
    S,
}

impl PaddingTb {
    const fn name(self) -> &'static str {
        match self {
            Self::Xxs => "--td-comp-paddingTB-xxs",
            Self::Xs => "--td-comp-paddingTB-xs",
            Self::S => "--td-comp-paddingTB-s",
        }
    }

    pub(super) const fn value(self) -> f64 {
        match self {
            Self::Xxs => 2.0,
            Self::Xs => 4.0,
            Self::S => 8.0,
        }
    }
}

impl SizeToken {
    /// TDesign CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Comp(height) => height.name(),
            Self::PaddingLr(padding) => padding.name(),
            Self::PaddingTb(padding) => padding.name(),
            Self::Spacer => "--td-spacer",
            Self::SpacerHalf => "--td-spacer-s",
            Self::SpacerDouble => "--td-spacer-2",
            Self::Icon => "--td-icon-default",
        }
    }

    pub(super) const fn value(self) -> f64 {
        match self {
            Self::Comp(height) => height.value(),
            Self::PaddingLr(padding) => padding.value(),
            Self::PaddingTb(padding) => padding.value(),
            Self::Spacer => 8.0,
            Self::SpacerHalf => 4.0,
            Self::SpacerDouble => 16.0,
            Self::Icon => 16.0,
        }
    }
}

/// 圆角 token（`--td-radius-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RadiusToken {
    /// 2。
    Small,
    /// 3（按钮 / 输入框默认）。
    Default,
    /// 6。
    Medium,
    /// 9。
    Large,
    /// 12。
    ExtraLarge,
    /// 999（胶囊）。
    Round,
}

impl RadiusToken {
    /// TDesign CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Small => "--td-radius-small",
            Self::Default => "--td-radius-default",
            Self::Medium => "--td-radius-medium",
            Self::Large => "--td-radius-large",
            Self::ExtraLarge => "--td-radius-extraLarge",
            Self::Round => "--td-radius-round",
        }
    }

    pub(super) const fn value(self) -> f64 {
        match self {
            Self::Small => 2.0,
            Self::Default => 3.0,
            Self::Medium => 6.0,
            Self::Large => 9.0,
            Self::ExtraLarge => 12.0,
            Self::Round => 999.0,
        }
    }
}

/// 字号 / 行高 / 字重的一档（`--td-font-*`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// 字号。
    pub size: f64,
    /// 行高。
    pub line_height: f64,
    /// 字重（CSS 数值）。
    pub weight: u16,
}

impl TextStyle {
    const fn new(size: f64, line_height: f64, weight: u16) -> Self {
        Self {
            size,
            line_height,
            weight,
        }
    }
}

/// 字体 token（`--td-font-*`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontToken {
    /// 12 / 20。
    BodySmall,
    /// 14 / 22（控件默认）。
    BodyMedium,
    /// 16 / 24。
    BodyLarge,
    /// 14 / 22 / 600。
    TitleSmall,
    /// 16 / 24 / 600。
    TitleMedium,
    /// 18 / 26 / 600。
    TitleLarge,
    /// 24 / 32 / 600。
    HeadlineSmall,
    /// 28 / 36 / 600。
    HeadlineMedium,
}

impl FontToken {
    /// TDesign CSS 变量名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::BodySmall => "--td-font-body-small",
            Self::BodyMedium => "--td-font-body-medium",
            Self::BodyLarge => "--td-font-body-large",
            Self::TitleSmall => "--td-font-title-small",
            Self::TitleMedium => "--td-font-title-medium",
            Self::TitleLarge => "--td-font-title-large",
            Self::HeadlineSmall => "--td-font-headline-small",
            Self::HeadlineMedium => "--td-font-headline-medium",
        }
    }

    pub(super) const fn value(self) -> TextStyle {
        match self {
            Self::BodySmall => TextStyle::new(12.0, 20.0, 400),
            Self::BodyMedium => TextStyle::new(14.0, 22.0, 400),
            Self::BodyLarge => TextStyle::new(16.0, 24.0, 400),
            Self::TitleSmall => TextStyle::new(14.0, 22.0, 600),
            Self::TitleMedium => TextStyle::new(16.0, 24.0, 600),
            Self::TitleLarge => TextStyle::new(18.0, 26.0, 600),
            Self::HeadlineSmall => TextStyle::new(24.0, 32.0, 600),
            Self::HeadlineMedium => TextStyle::new(28.0, 36.0, 600),
        }
    }
}

/// 任意 token（用于枚举、覆盖与内省）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Token {
    /// 颜色。
    Color(ColorToken),
    /// 尺寸。
    Size(SizeToken),
    /// 圆角。
    Radius(RadiusToken),
    /// 字体。
    Font(FontToken),
    /// 阴影。
    Shadow(ShadowToken),
}

impl Token {
    /// TDesign CSS 变量名。
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Color(token) => token.name(),
            Self::Size(token) => token.name().to_owned(),
            Self::Radius(token) => token.name().to_owned(),
            Self::Font(token) => token.name().to_owned(),
            Self::Shadow(token) => token.name().to_owned(),
        }
    }
}

/// token 的取值。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TokenValue {
    /// 颜色。
    Color(Color),
    /// 逻辑像素。
    Px(f64),
    /// 文字档。
    Text(TextStyle),
    /// 三层阴影。
    Shadow(ShadowSpec),
}

/// 一张 token 表：`Token → TokenValue`。
///
/// 用 `BTreeMap` 而不是 `HashMap`：调试与快照（打印全部 token）时顺序稳定，
/// token 数量在百级以内，查找代价可忽略。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tokens {
    entries: BTreeMap<Token, TokenValue>,
}

impl Tokens {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// token 数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空表。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 按任意 token 取值。
    #[must_use]
    pub fn get(&self, token: Token) -> Option<TokenValue> {
        self.entries.get(&token).copied()
    }

    /// 直接查颜色（类型不符时返回 `None`）。
    #[must_use]
    pub fn color(&self, token: ColorToken) -> Option<Color> {
        match self.get(Token::Color(token)) {
            Some(TokenValue::Color(color)) => Some(color),
            _ => None,
        }
    }

    /// 遍历全部 token（顺序稳定）。
    pub fn iter(&self) -> impl Iterator<Item = (Token, TokenValue)> + '_ {
        self.entries.iter().map(|(token, value)| (*token, *value))
    }

    pub(super) fn insert(&mut self, token: Token, value: TokenValue) {
        self.entries.insert(token, value);
    }
}
