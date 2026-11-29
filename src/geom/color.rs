//! 颜色（8 位 RGBA，**非预乘**）。
//!
//! 全库唯一的颜色类型：声明面、渲染 IR、文本样式、光栅后端共用同一份
//! （`r`/`g`/`b`/`a` 各 `u8`，非预乘），不做任何色彩空间换算。
//!
//! 颜色**不是几何输入**：排版与布局不读颜色，换色只重画、不重排。

/// 8 位 RGBA，alpha 直通（非预乘）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// 全透明。
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// 不透明黑。
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// 不透明白。
    pub const WHITE: Self = Self::rgb(0xff, 0xff, 0xff);

    /// 四通道构造。
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// 不透明色。
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 0xff)
    }

    /// 带 alpha 的颜色（与 [`Self::new`] 等价，命名贴近 CSS 习惯）。
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::new(r, g, b, a)
    }

    /// 替换 alpha。
    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self::new(self.r, self.g, self.b, a)
    }

    /// 是否完全透明（alpha 为 0 的图层不产生绘制）。
    #[must_use]
    pub const fn is_transparent(self) -> bool {
        self.a == 0
    }

    /// 按 RGBA 顺序展开。
    #[must_use]
    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// 解析 `#RGB` / `#RRGGBB`（大小写不敏感；无 alpha 时取 0xff）。
    ///
    /// Design Token 表用它写色值：`Color::from_hex("#0052d9")`。
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let digits = hex.strip_prefix('#')?;
        let byte = |at: usize| -> Option<u8> { u8::from_str_radix(digits.get(at..at + 2)?, 16).ok() };
        match digits.len() {
            3 => {
                let expand = |at: usize| -> Option<u8> {
                    let c = *digits.as_bytes().get(at)?;
                    let n = u8::from_str_radix(std::str::from_utf8(&[c]).ok()?, 16).ok()?;
                    Some(n * 17)
                };
                Some(Self::rgb(expand(0)?, expand(1)?, expand(2)?))
            }
            6 => Some(Self::rgb(byte(0)?, byte(2)?, byte(4)?)),
            _ => None,
        }
    }

    /// 输出 `#rrggbb`（丢弃 alpha）。
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl From<[u8; 4]> for Color {
    fn from([r, g, b, a]: [u8; 4]) -> Self {
        Self::new(r, g, b, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_is_opaque() {
        assert_eq!(Color::rgb(1, 2, 3).a, 0xff);
        assert!(!Color::rgb(1, 2, 3).is_transparent());
    }

    #[test]
    fn with_alpha_keeps_rgb() {
        let c = Color::rgb(0x10, 0x20, 0x30).with_alpha(0x80);
        assert_eq!(c.to_array(), [0x10, 0x20, 0x30, 0x80]);
    }

    #[test]
    fn transparent_is_alpha_zero() {
        assert!(Color::TRANSPARENT.is_transparent());
        assert_eq!(Color::TRANSPARENT.a, 0);
    }

    #[test]
    fn array_roundtrip() {
        let c = Color::from([1, 2, 3, 4]);
        assert_eq!(c.to_array(), [1, 2, 3, 4]);
    }
}
