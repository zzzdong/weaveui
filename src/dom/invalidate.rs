//! 失效分类：**一次属性写入影响哪几类缓存**的唯一判断表。
//!
//! 所有写入（`Dom::set_data` / `set_layout` / `set_visual` / 结构变更）都经过这里，
//! 调用方不需要也不允许自己判断「要不要重排 / 要不要重画」。
//!
//! 三类影响：
//! - `layout`：参与 flex 求解的字段变了 → 重排；
//! - `visual`：只影响像素 → 重画；
//! - `shape`：文本测量输入变了 → 作废排版缓存（与 `layout` 同时发生）。

use super::change::StyleChange;
use super::data::NodeData;
use super::style::StyleRef;

/// 一次写入的失效影响。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Change {
    /// 需要重排。
    pub layout: bool,
    /// 需要重绘。
    pub visual: bool,
    /// 需要作废文本排版缓存。
    pub shape: bool,
}

impl Change {
    /// 三类都为空：数据变了但没有可见影响（例如输入框初值、滑块初值）。
    #[must_use]
    pub fn is_empty(self) -> bool {
        !self.layout && !self.visual && !self.shape
    }

    /// 累加另一次分类结果。
    pub fn merge(&mut self, other: Self) {
        self.layout |= other.layout;
        self.visual |= other.visual;
        self.shape |= other.shape;
    }
}

/// 比较一份节点数据的两个版本会带来哪些失效。
///
/// `initial`（输入框初值）与 `SliderSpec::value`（滑块初值）是**状态面**的种子，
/// 它们的写入不产生任何失效：真相在 `Node.state`，改种子不得覆盖运行时状态。
#[must_use]
pub fn between(old_data: &NodeData, old_style: StyleRef<'_>, new_data: &NodeData, new_style: StyleRef<'_>) -> Change {
    let style_change = StyleChange::between(old_style, new_style);
    let mut change = Change {
        layout: style_change.layout,
        visual: style_change.visual,
        shape: false,
    };
    if old_data.kind() != new_data.kind() {
        change.layout = true;
        change.visual = true;
        change.shape = true;
        return change;
    }

    match (old_data, new_data) {
        (
            NodeData::Text {
                content: old_content,
                font: old_font,
            },
            NodeData::Text {
                content: new_content,
                font: new_font,
            },
        ) => {
            if old_content != new_content || old_font != new_font {
                change.layout = true;
                change.shape = true;
            }
            if old_content != new_content {
                change.visual = true;
            }
        }
        (
            NodeData::TextInput {
                font: old_font,
                multiline: old_multiline,
                secure: old_secure,
                passive: old_passive,
                placeholder: old_placeholder,
                placeholder_color: old_placeholder_color,
                selection_color: old_selection_color,
                // `initial` 是状态种子；`ime` 只影响编辑器行为，不改像素，二者有意忽略。
                ..
            },
            NodeData::TextInput {
                font: new_font,
                multiline: new_multiline,
                secure: new_secure,
                passive: new_passive,
                placeholder: new_placeholder,
                placeholder_color: new_placeholder_color,
                selection_color: new_selection_color,
                ..
            },
        ) => {
            if old_font != new_font || old_multiline != new_multiline {
                change.layout = true;
                change.visual = true;
            }
            if old_placeholder != new_placeholder
                || old_placeholder_color != new_placeholder_color
                || old_selection_color != new_selection_color
                || old_secure != new_secure
                || old_passive != new_passive
            {
                change.visual = true;
            }
        }
        (
            NodeData::Scroll {
                axis: old_axis,
                scrollbar: old_scrollbar,
            },
            NodeData::Scroll {
                axis: new_axis,
                scrollbar: new_scrollbar,
            },
        ) => {
            if old_axis != new_axis {
                change.layout = true;
            }
            if old_scrollbar != new_scrollbar {
                change.visual = true;
            }
        }
        (
            NodeData::Icon {
                icon: old_icon,
                size: old_size,
            },
            NodeData::Icon {
                icon: new_icon,
                size: new_size,
            },
        ) => {
            if old_size != new_size {
                change.layout = true;
            }
            if old_icon != new_icon || old_size != new_size {
                change.visual = true;
            }
        }
        (
            NodeData::Image {
                data: old_image,
                fit: old_fit,
                quality: old_quality,
            },
            NodeData::Image {
                data: new_image,
                fit: new_fit,
                quality: new_quality,
            },
        ) => {
            if old_image != new_image || old_fit != new_fit || old_quality != new_quality {
                change.visual = true;
            }
            if old_image.width != new_image.width || old_image.height != new_image.height {
                change.layout = true;
            }
        }
        (NodeData::Slider(old_spec), NodeData::Slider(new_spec))
            if old_spec.min != new_spec.min
                || old_spec.max != new_spec.max
                || old_spec.thumb_size != new_spec.thumb_size
                || old_spec.fill_color != new_spec.fill_color
                || old_spec.thumb_color != new_spec.thumb_color
                || old_spec.thumb_border_width != new_spec.thumb_border_width =>
        {
            // 取值范围也是绘制输入：把手位置由 `(value - min) / (max - min)` 决定。
            change.visual = true;
        }
        _ => {}
    }
    change
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::Style;
    use crate::geom::Color;

    fn text(content: &str) -> NodeData {
        NodeData::Text {
            content: content.into(),
            font: Default::default(),
        }
    }

    #[test]
    fn identical_parts_produce_no_invalidation() {
        assert!(
            between(
                &text("a"),
                Style::default().as_ref(),
                &text("a"),
                Style::default().as_ref()
            )
            .is_empty()
        );
    }

    #[test]
    fn text_content_change_relayouts_repaints_and_reshapes() {
        let change = between(
            &text("a"),
            Style::default().as_ref(),
            &text("b"),
            Style::default().as_ref(),
        );
        assert!(change.layout && change.visual && change.shape);
    }

    #[test]
    fn style_channels_are_independent() {
        let mut wide = Style::default();
        wide.layout.width = crate::dom::Length::px(120.0);
        let change = between(&text("a"), Style::default().as_ref(), &text("a"), wide.as_ref());
        assert!(change.layout && !change.visual);

        let mut colored = Style::default();
        colored.visual.background = Color::WHITE;
        let change = between(&text("a"), Style::default().as_ref(), &text("a"), colored.as_ref());
        assert!(!change.layout && change.visual);
    }

    #[test]
    fn input_initial_value_is_not_an_invalidation() {
        let old = NodeData::TextInput {
            initial: "a".into(),
            placeholder: "".into(),
            font: Default::default(),
            multiline: false,
            secure: false,
            placeholder_color: None,
            selection_color: None,
            passive: false,
            ime: true,
            context_menu: true,
        };
        let mut new = old.clone();
        if let NodeData::TextInput { initial, .. } = &mut new {
            *initial = "b".into();
        }
        assert!(between(&old, Style::default().as_ref(), &new, Style::default().as_ref()).is_empty());
    }
}
