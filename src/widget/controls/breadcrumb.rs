//! `breadcrumb` 控件：面包屑导航（TDesign：普通项占位灰，当前项主色，hover 品牌色）。

use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, EventFlow, FlexDirection, Icon, LayoutStyle, NodeData, PointerEvents, UiEvent, UiEventKind,
    VisualStyle,
};
use crate::geom::Size;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{FontToken, Shade, TextToken};

/// 面包屑值句柄。
#[derive(Debug, Clone)]
pub struct Breadcrumb {
    /// 根节点。
    pub root: Element,
    /// 各级文案节点。
    pub items: Vec<Element>,
}

super::util::impl_widget_handle!(Breadcrumb);

pub(crate) struct BreadcrumbWidget {
    root: Element,
    labels: Vec<Arc<str>>,
    items: Vec<Element>,
    hovered: Option<Element>,
}

impl Breadcrumb {
    /// 从 XML 属性创建面包屑。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let items = item_list(attrs);
        let items_refs: Vec<&str> = items.iter().map(|s| s.as_str()).collect();
        Self::build(cx, parent, &items_refs)
    }

    /// 在父节点下建一条面包屑；最后一级是当前项。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str]) -> Self {
        let labels: Vec<Arc<str>> = labels.iter().map(|label| Arc::from(*label)).collect();
        let handle = cx.mount_control(parent, BreadcrumbWidget::new(labels));
        Self {
            root: handle.root,
            items: text_children(cx, handle.root),
        }
    }
}

fn text_children(cx: &Ctx<'_>, root: Element) -> Vec<Element> {
    let Some(node) = cx.node(root) else {
        return Vec::new();
    };
    node.child_nodes()
        .iter()
        .copied()
        .filter(|id| {
            cx.node(*id)
                .is_some_and(|node| matches!(node.data(), NodeData::Text { .. }))
        })
        .collect()
}

impl BreadcrumbWidget {
    fn new(labels: Vec<Arc<str>>) -> Self {
        Self {
            root: Element::default(),
            labels,
            items: Vec::new(),
            hovered: None,
        }
    }

    fn apply(&self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let last = self.items.len().saturating_sub(1);
        for (index, node) in self.items.iter().enumerate() {
            let mut visual = VisualStyle::default();
            visual.color = if index == last {
                theme.text(TextToken::Primary)
            } else if self.hovered == Some(*node) {
                theme.brand(Shade::Base)
            } else {
                theme.text(TextToken::Placeholder)
            };
            cx.edit_layout(*node, |layout| *layout = LayoutStyle::default());
            cx.edit_visual(*node, |slot| *slot = visual);
        }
    }
}

impl Widget for BreadcrumbWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(4.0, 0.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, VisualStyle::default());

        for (index, label) in self.labels.iter().enumerate() {
            let node = cx.create_child(
                root,
                NodeData::Text {
                    content: Arc::clone(label),
                    font: font_spec(theme.font(FontToken::BodySmall)),
                },
            );
            self.items.push(node);
            if index + 1 < self.labels.len() {
                let separator = cx.create_child(
                    root,
                    NodeData::Icon {
                        icon: Icon::ChevronRight,
                        size: 12.0,
                    },
                );
                let mut sep_visual = VisualStyle::default();
                sep_visual.color = theme.text(TextToken::Placeholder);
                sep_visual.pointer_events = PointerEvents::None;
                cx.set_layout(separator, LayoutStyle::default());
                cx.set_visual(separator, sep_visual);
            }
        }
        self.root = root;
        self.apply(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.items.iter().copied().find(|node| *node == event.target),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply(cx);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply(cx);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Breadcrumb {
    fn kind(&self) -> &'static str {
        "<Breadcrumb>"
    }
    fn node(&self) -> Element {
        self.root
    }
}
