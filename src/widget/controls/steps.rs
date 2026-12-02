//! `steps` 控件：横向步骤条。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, Style, VisualStyle, WidgetId};
use crate::geom::{Corners, Size};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{ControlTone, FontToken, Shade, TextToken};

/// 步骤条值句柄。
#[derive(Debug, Clone)]
pub struct Steps {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    marks: Vec<Element>,
}

enum StepsMsg {
    Current(usize),
}

pub(crate) struct StepsWidget {
    root: Element,
    labels: Vec<Arc<str>>,
    marks: Vec<Element>,
    labels_nodes: Vec<Element>,
    current: usize,
}

impl Steps {
    /// 在父节点下建一条步骤条（`current` 从 0 计）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str], current: usize) -> Self {
        let labels: Vec<Arc<str>> = labels.iter().map(|label| Arc::from(*label)).collect();
        let handle = cx.mount_control(parent, StepsWidget::new(labels, current));
        Self {
            id: handle.id,
            root: handle.root,
            marks: mark_nodes(cx, handle.root),
        }
    }

    /// 把某一步的标记节点返回（锚定 / 测试用）。
    #[must_use]
    pub fn mark_root(&self, index: usize) -> Option<Element> {
        self.marks.get(index).copied()
    }

    /// 切换当前步，越界夹到最后一步。
    pub fn set_current(&self, cx: &mut Ctx<'_>, current: usize) {
        cx.tell(self.id, StepsMsg::Current(current));
    }
}

fn mark_nodes(cx: &Ctx<'_>, root: Element) -> Vec<Element> {
    let Some(node) = cx.node(root) else {
        return Vec::new();
    };
    node.child_nodes()
        .iter()
        .filter_map(|step| {
            let children = cx.node(*step)?.child_nodes();
            (children.len() >= 2).then(|| children[0])
        })
        .collect()
}

impl StepsWidget {
    fn new(labels: Vec<Arc<str>>, current: usize) -> Self {
        Self {
            root: Element::default(),
            labels,
            marks: Vec::new(),
            labels_nodes: Vec::new(),
            current,
        }
    }

    fn set_current(&mut self, cx: &mut Ctx<'_>, current: usize) {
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
            mark_visual.corner_radius = Corners::all(theme.radius(crate::widget::theme::RadiusToken::Round));
            mark_visual.background = if done || active {
                colors.fill
            } else {
                theme.bg(crate::widget::theme::BgToken::SecondaryContainer)
            };
            mark_visual.color = if done || active {
                colors.on_fill
            } else {
                theme.text(TextToken::Placeholder)
            };
            cx.set_layout(*mark, mark_layout);
            cx.set_visual(*mark, mark_visual);
            let mut label_visual = VisualStyle::default();
            label_visual.color = if active {
                theme.brand(Shade::Base)
            } else if done {
                theme.text(TextToken::Primary)
            } else {
                theme.text(TextToken::Placeholder)
            };
            cx.set_layout(self.labels_nodes[index], LayoutStyle::default());
            cx.set_visual(self.labels_nodes[index], label_visual);
        }
    }
}

impl Widget for StepsWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        cx.set_layout(root, layout);
        cx.set_visual(root, VisualStyle::default());

        for (index, label) in self.labels.iter().enumerate() {
            if index > 0 {
                let connector = cx.create_child(root, NodeData::Div);
                let mut line = Style::default();
                line.layout.flex_grow = 1.0;
                line.layout.height = Length::px(2.0);
                line.visual.background = theme.border(crate::widget::theme::BorderToken::Level2);
                cx.set_layout(connector, line.layout);
                cx.set_visual(connector, line.visual);
            }
            let step = cx.create_child(root, NodeData::Div);
            let mut step_layout = LayoutStyle::default();
            step_layout.direction = FlexDirection::Column;
            step_layout.align_items = AlignItems::Center;
            step_layout.gap = Size::new(0.0, 4.0);
            cx.set_layout(step, step_layout);
            cx.set_visual(step, VisualStyle::default());

            let mark = cx.create_child(
                step,
                NodeData::Text {
                    content: (index + 1).to_string().into(),
                    font: font_spec(theme.font(FontToken::BodySmall)),
                },
            );
            self.marks.push(mark);
            let label_node = cx.create_child(
                step,
                NodeData::Text {
                    content: Arc::clone(label),
                    font: font_spec(theme.font(FontToken::BodySmall)),
                },
            );
            self.labels_nodes.push(label_node);
        }
        self.root = root;
        self.current = self.current.min(self.marks.len().saturating_sub(1));
        self.set_current(cx, self.current);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.set_current(cx, self.current);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(StepsMsg::Current(current)) = msg.downcast_ref::<StepsMsg>() else {
            return false;
        };
        self.set_current(cx, *current);
        true
    }
}
