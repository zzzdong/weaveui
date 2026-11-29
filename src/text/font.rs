//! 字体参数：声明面、编辑器与测量共用的纯值类型。
//!
//! 它属于文本底座而不是 `element`：`editor` 与 `text::measure` 都要用它，放回
//! `element` 会形成 `element → editor → text → element` 的模块环。`element` 只把
//! 它当声明值再导出（`element::FontSpec` 仍是公开入口）。

use std::sync::Arc;

/// 字体整形参数（纯数据）。
#[derive(Debug, Clone, PartialEq)]
pub struct FontSpec {
    /// 字体族（`None` = 引擎默认）。
    pub family: Option<Arc<str>>,
    /// 字号（逻辑像素）。
    pub size: f64,
    /// 字重（CSS 数值，400 = regular）。
    pub weight: u16,
    /// 是否斜体。
    pub italic: bool,
    /// 行高（`None` = 由字体行高度量决定）。
    pub line_height: Option<f64>,
}

impl Default for FontSpec {
    fn default() -> Self {
        Self {
            family: None,
            size: 16.0,
            weight: 400,
            italic: false,
            line_height: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_renderable() {
        let f = FontSpec::default();
        assert_eq!(f.size, 16.0);
        assert_eq!(f.weight, 400);
        assert!(f.family.is_none());
    }
}
