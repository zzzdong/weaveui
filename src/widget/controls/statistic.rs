//! `statistic` 控件：统计数值（标签 + 大号数字）。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{Element, FlexDirection, FontSpec, LayoutStyle, NodeData, VisualStyle, WidgetId};
use crate::geom::Size;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{FontToken, TextToken};

/// 统计值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Statistic {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
}

enum StatisticMsg {
    Value(Arc<str>),
}

pub(crate) struct StatisticWidget {
    root: Element,
    label: Element,
    value: Element,
    label_text: Arc<str>,
    value_text: Arc<str>,
}

impl Statistic {
    /// 在父节点下建一个统计值。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: &str, value: &str) -> Self {
        let handle = cx.mount_control(parent, StatisticWidget::new(Arc::from(label), Arc::from(value)));
        Self {
            id: handle.id,
            root: handle.root,
        }
    }

    /// 更新数值。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: &str) {
        cx.tell(self.id, StatisticMsg::Value(Arc::from(value)));
    }
}

impl StatisticWidget {
    fn new(label: Arc<str>, value: Arc<str>) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            value: Element::default(),
            label_text: label,
            value_text: value,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Column;
        layout.gap = Size::new(0.0, 4.0);
        cx.set_layout(self.root, layout);
        cx.set_visual(self.root, VisualStyle::default());

        let mut label_visual = VisualStyle::default();
        label_visual.color = theme.text(TextToken::Secondary);
        cx.set_layout(self.label, LayoutStyle::default());
        cx.set_visual(self.label, label_visual);

        let mut value_visual = VisualStyle::default();
        value_visual.color = theme.text(TextToken::Primary);
        cx.set_layout(self.value, LayoutStyle::default());
        cx.set_visual(self.value, value_visual);
    }
}

impl Widget for StatisticWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.label_text),
                font: font_spec(theme.font(FontToken::BodySmall)),
            },
        );
        let display_font = FontSpec {
            size: 28.0,
            weight: 600,
            ..FontSpec::default()
        };
        let value = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::clone(&self.value_text),
                font: display_font,
            },
        );
        self.root = root;
        self.label = label;
        self.value = value;
        self.apply(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(StatisticMsg::Value(value)) = msg.downcast_ref::<StatisticMsg>() else {
            return false;
        };
        self.value_text = Arc::clone(value);
        cx.set_text(self.value, Arc::clone(value));
        true
    }
}
