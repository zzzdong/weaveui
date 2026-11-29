//! 声明写回的失效分类：重排与重绘两条通道。

use super::style::StyleRef;

/// 一次声明变化造成的失效类型。
///
/// `layout` 交给布局层收敛成脏边界，`visual` 由上层并进单矩形损伤；
/// 两者都为 false 表示这次变化不需要任何重画。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StyleChange {
    /// 需要重排。
    pub layout: bool,
    /// 需要重绘。
    pub visual: bool,
}

impl StyleChange {
    /// 比较两份样式视图。
    #[must_use]
    pub fn between(old: StyleRef<'_>, new: StyleRef<'_>) -> Self {
        Self {
            layout: old.layout_fields_changed(new),
            visual: old.visual_fields_changed(new),
        }
    }

    /// 两类失效都没有。
    #[must_use]
    pub fn is_empty(self) -> bool {
        !self.layout && !self.visual
    }

    /// 累加另一次分类结果。
    pub fn merge(&mut self, other: Self) {
        self.layout |= other.layout;
        self.visual |= other.visual;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::style::Style;
    use crate::geom::Color;

    #[test]
    fn identical_styles_produce_no_change() {
        let a = Style::default();
        let b = Style::default();
        assert!(StyleChange::between(a.as_ref(), b.as_ref()).is_empty());
    }

    #[test]
    fn layout_and_visual_are_independent_channels() {
        let base = Style::default();
        let mut moved = Style::default();
        moved.layout.width = crate::dom::Length::px(120.0);
        let change = StyleChange::between(base.as_ref(), moved.as_ref());
        assert!(change.layout);
        assert!(!change.visual);

        let mut recolored = Style::default();
        recolored.visual.background = Color::WHITE;
        let change = StyleChange::between(base.as_ref(), recolored.as_ref());
        assert!(!change.layout);
        assert!(change.visual);
    }

    #[test]
    fn merge_accumulates_both_channels() {
        let mut acc = StyleChange::default();
        acc.merge(StyleChange {
            layout: true,
            visual: false,
        });
        acc.merge(StyleChange {
            layout: false,
            visual: true,
        });
        assert_eq!(
            acc,
            StyleChange {
                layout: true,
                visual: true,
            }
        );
    }
}
