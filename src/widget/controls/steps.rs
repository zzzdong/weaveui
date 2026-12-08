//! `steps` 控件：横向步骤条。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, LayoutStyle, Length, NodeData, Style};
use crate::geom::{Corners, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list, usize_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, ControlTone, FontToken, RadiusToken, Shade, TextToken};

/// 步骤条值句柄。
#[derive(Debug, Clone)]
pub struct Steps {
    /// 根节点。
    pub root: Element,
    marks: Vec<Element>,
    labels: Vec<Element>,
    current: Rc<Cell<usize>>,
}

super::util::impl_widget_handle!(Steps);

pub(crate) struct StepsWidget {
    root: Element,
    labels_text: Vec<Arc<str>>,
    marks: Vec<Element>,
    labels: Vec<Element>,
    current: Rc<Cell<usize>>,
}

impl Steps {
    /// 从 XML 属性创建步骤条。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let items = item_list(attrs);
        let items_refs: Vec<&str> = items.iter().map(|s| s.as_str()).collect();
        let current = usize_attr(attrs, "current", 0);
        Self::build(cx, parent, &items_refs, current)
    }

    /// 在父节点下建一条步骤条（`current` 从 0 计）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str], current: usize) -> Self {
        let labels: Vec<Arc<str>> = labels.iter().map(|label| Arc::from(*label)).collect();
        let state = Rc::new(Cell::new(current));
        let handle = cx.mount_control(parent, StepsWidget::new(labels, Rc::clone(&state)));
        let (marks, labels_nodes) = layout_nodes(cx, handle.root);
        let current = current.min(marks.len().saturating_sub(1));
        StepsWidget::render(cx, &marks, &labels_nodes, current);
        Self {
            root: handle.root,
            marks,
            labels: labels_nodes,
            current: state,
        }
    }

    /// 把某一步的标记节点返回（锚定 / 测试用）。
    #[must_use]
    pub fn mark_root(&self, index: usize) -> Option<Element> {
        self.marks.get(index).copied()
    }

    /// 切换当前步，越界夹到最后一步。
    pub fn set_current(&self, cx: &mut Ctx<'_>, current: usize) {
        let current = current.min(self.marks.len().saturating_sub(1));
        self.current.set(current);
        StepsWidget::render(cx, &self.marks, &self.labels, current);
    }
}

/// 每个 step 的第一个子节点是标记，第二个是文案。
fn layout_nodes(cx: &Ctx<'_>, root: Element) -> (Vec<Element>, Vec<Element>) {
    let mut marks = Vec::new();
    let mut labels = Vec::new();
    let Some(node) = cx.node(root) else {
        return (marks, labels);
    };
    for step in node.child_nodes() {
        let Some(children) = cx.node(*step).map(|node| node.child_nodes().to_vec()) else {
            continue;
        };
        if children.len() >= 2 {
            marks.push(children[0]);
            labels.push(children[1]);
        }
    }
    (marks, labels)
}

impl StepsWidget {
    fn new(labels_text: Vec<Arc<str>>, current: Rc<Cell<usize>>) -> Self {
        Self {
            root: Element::default(),
            labels_text,
            marks: Vec::new(),
            labels: Vec::new(),
            current,
        }
    }

    fn render(cx: &mut Ctx<'_>, marks: &[Element], labels: &[Element], current: usize) {
        let theme = cx.theme_shared();
        let colors = theme.tone(ControlTone::Primary);
        let radius = theme.radius(RadiusToken::Round);
        let idle_bg = theme.bg(BgToken::SecondaryContainer);
        let placeholder = theme.text(TextToken::Placeholder);
        let primary = theme.text(TextToken::Primary);
        let brand = theme.brand(Shade::Base);
        for (index, mark) in marks.iter().enumerate() {
            let done = index < current;
            let active = index == current;
            let (background, color) = if done || active {
                (colors.fill, colors.on_fill)
            } else {
                (idle_bg, placeholder)
            };
            cx.edit_layout(*mark, |layout| {
                layout.width = Length::px(22.0);
                layout.height = Length::px(22.0);
                layout.flex_shrink = 0.0;
                layout.align_items = AlignItems::Center;
                layout.justify_content = crate::dom::JustifyContent::Center;
            });
            cx.edit_visual(*mark, |visual| {
                visual.text_align = crate::dom::TextAlign::Center;
                visual.corner_radius = Corners::all(radius);
                visual.background = background;
                visual.color = color;
            });
            if let Some(label) = labels.get(index) {
                let label_color = if active {
                    brand
                } else if done {
                    primary
                } else {
                    placeholder
                };
                cx.edit_visual(*label, |visual| visual.color = label_color);
            }
        }
    }
}

impl Widget for StepsWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        cx.set_layout(root, {
            let mut layout = LayoutStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout
        });
        for (index, label) in self.labels_text.iter().enumerate() {
            if index > 0 {
                let connector = cx.create_child(root, NodeData::Div);
                let mut line = Style::default();
                line.layout.flex_grow = 1.0;
                line.layout.height = Length::px(2.0);
                line.visual.background = theme.border(BorderToken::Level2);
                cx.set_layout(connector, line.layout);
                cx.set_visual(connector, line.visual);
            }
            let step = cx.create_child(root, NodeData::Div);
            let mut step_layout = LayoutStyle::default();
            step_layout.direction = FlexDirection::Column;
            step_layout.align_items = AlignItems::Center;
            step_layout.gap = Size::new(0.0, 4.0);
            cx.set_layout(step, step_layout);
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
            self.labels.push(label_node);
        }
        self.root = root;
        let current = self.current.get().min(self.marks.len().saturating_sub(1));
        Self::render(cx, &self.marks, &self.labels, current);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let current = self.current.get().min(self.marks.len().saturating_sub(1));
        Self::render(cx, &self.marks, &self.labels, current);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Steps {
    fn kind(&self) -> &'static str {
        "<Steps>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.set_current(cx, value as usize);
    }
    fn mark_root(&self, index: usize) -> Option<Element> {
        Steps::mark_root(self, index)
    }
}
