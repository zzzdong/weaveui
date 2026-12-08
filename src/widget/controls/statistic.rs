//! `statistic` 控件：统计数值（标签 + 大号数字）。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{Element, FlexDirection, FontSpec, NodeData};
use crate::geom::Size;
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{FontToken, TextToken};

/// 统计值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Statistic {
    /// 根节点。
    pub root: Element,
    value: Element,
}

super::util::impl_widget_handle!(Statistic);

pub(crate) struct StatisticWidget {
    root: Element,
    label: Element,
    value: Element,
}

impl Statistic {
    /// 从 XML 属性创建统计值。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let label = util_attr(attrs, "label").unwrap_or("");
        let value = util_attr(attrs, "value").unwrap_or("0");
        Self::build(cx, parent, label, value)
    }

    /// 在父节点下建一个统计值。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: &str, value: &str) -> Self {
        let handle = cx.mount_control(parent, StatisticWidget::new());
        let (label_node, value_node) = {
            let children = cx.node(handle.root).expect("统计值根节点存在").child_nodes();
            (children[0], children[1])
        };
        cx.set_text(label_node, label);
        cx.set_text(value_node, value);
        Self {
            root: handle.root,
            value: value_node,
        }
    }

    /// 更新数值：直接写文本节点。
    pub fn set_value(&self, cx: &mut Ctx<'_>, value: &str) {
        cx.set_text(self.value, value);
    }
}

impl StatisticWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            value: Element::default(),
        }
    }

    fn render(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let secondary = theme.text(TextToken::Secondary);
        let primary = theme.text(TextToken::Primary);
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.gap = Size::new(0.0, 4.0);
        });
        cx.edit_visual(self.label, |visual| visual.color = secondary);
        cx.edit_visual(self.value, |visual| visual.color = primary);
    }
}

impl Widget for StatisticWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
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
                content: Arc::from(""),
                font: display_font,
            },
        );
        self.root = root;
        self.label = label;
        self.value = value;
        self.render(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.render(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Statistic {
    fn kind(&self) -> &'static str {
        "<Statistic>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        self.set_value(cx, value);
    }
}
