//! `steps` 控件：横向步骤条。

use super::ctx::Ctx;
use super::theme::{ControlTone, FontToken, Shade, TextToken};
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, Style, VisualStyle};
use crate::geom::{Corners, Size};

/// 步骤条句柄。
pub struct Steps {
    /// 根节点。
    pub root: Element,
    marks: Vec<Element>,
    labels: Vec<Element>,
    current: usize,
}

impl Steps {
    /// 在父节点下建一条步骤条（`current` 从 0 计）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str], current: usize) -> Self {
        let theme = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let mut marks = Vec::with_capacity(labels.len());
        let mut label_nodes = Vec::with_capacity(labels.len());
        for (index, label) in labels.iter().enumerate() {
            if index > 0 {
                let connector = cx.create_child(root, NodeData::Div);
                let mut line = Style::default();
                line.layout.flex_grow = 1.0;
                line.layout.height = Length::px(2.0);
                line.visual.background = theme.border(super::theme::BorderToken::Level2);
                {
                    let parts = line;
                    cx.set_layout(connector, parts.layout);
                    cx.set_visual(connector, parts.visual);
                }
            }
            let step = cx.create_child(root, NodeData::Div);
            let mut step_layout = LayoutStyle::default();
            let step_visual = VisualStyle::default();
            step_layout.direction = FlexDirection::Column;
            step_layout.align_items = AlignItems::Center;
            step_layout.gap = Size::new(0.0, 4.0);
            cx.set_layout(step, step_layout);
            cx.set_visual(step, step_visual.clone());

            let mark = cx.create_child(
                step,
                NodeData::Text {
                    content: (index + 1).to_string().into(),
                    font: font_spec(theme.font(FontToken::BodySmall)),
                },
            );
            let mut mark_layout = LayoutStyle::default();
            let mut mark_visual = VisualStyle::default();
            mark_layout.width = Length::px(22.0);
            mark_layout.height = Length::px(22.0);
            mark_layout.flex_shrink = 0.0;
            mark_layout.align_items = AlignItems::Center;
            mark_layout.justify_content = crate::dom::JustifyContent::Center;
            mark_visual.text_align = crate::dom::TextAlign::Center;
            mark_visual.corner_radius = Corners::all(theme.radius(super::theme::RadiusToken::Round));
            cx.set_layout(mark, mark_layout);
            cx.set_visual(mark, mark_visual.clone());
            marks.push(mark);

            let label_node = cx.create_child(
                step,
                NodeData::Text {
                    content: (*label).into(),
                    font: font_spec(theme.font(FontToken::BodySmall)),
                },
            );
            label_nodes.push(label_node);
        }
        let mut steps = Self {
            root,
            marks,
            labels: label_nodes,
            current: 0,
        };
        steps.set_current(cx, current);
        steps
    }

    /// 当前步（0 基）。
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// 把某一步的节点返回（锚定 / 测试用）。
    #[must_use]
    pub fn mark_root(&self, index: usize) -> Option<Element> {
        self.marks.get(index).copied()
    }

    /// 切换当前步，越界夹到最后一步。
    pub fn set_current(&mut self, cx: &mut Ctx<'_>, current: usize) {
        self.current = current.min(self.marks.len().saturating_sub(1));
        let theme = cx.theme_shared();
        let colors = theme.tone(ControlTone::Primary);
        for (index, mark) in self.marks.iter().enumerate() {
            let done = index < self.current;
            let active = index == self.current;
            let mut mark_layout = LayoutStyle::default();
            let mut mark_visual = VisualStyle::default();
            mark_layout.width = Length::px(22.0);
            mark_layout.height = Length::px(22.0);
            mark_layout.flex_shrink = 0.0;
            mark_layout.align_items = AlignItems::Center;
            mark_layout.justify_content = crate::dom::JustifyContent::Center;
            mark_visual.text_align = crate::dom::TextAlign::Center;
            mark_visual.corner_radius = Corners::all(theme.radius(super::theme::RadiusToken::Round));
            mark_visual.background = if done || active {
                colors.fill
            } else {
                theme.bg(super::theme::BgToken::SecondaryContainer)
            };
            mark_visual.color = if done || active {
                colors.on_fill
            } else {
                theme.text(TextToken::Placeholder)
            };
            cx.set_layout(*mark, mark_layout);
            cx.set_visual(*mark, mark_visual.clone());
            let label_layout = LayoutStyle::default();
            let mut label_visual = VisualStyle::default();
            // TDesign：进行中标题用品牌色，已完成用主文字，未开始用占位灰。
            label_visual.color = if active {
                theme.brand(Shade::Base)
            } else if done {
                theme.text(TextToken::Primary)
            } else {
                theme.text(TextToken::Placeholder)
            };
            cx.set_layout(self.labels[index], label_layout);
            cx.set_visual(self.labels[index], label_visual.clone());
        }
    }

    /// 从当前主题重建样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        let current = self.current;
        self.set_current(cx, current);
    }
}
