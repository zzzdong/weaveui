//! TreeSelect — 树形选择器。
//!
//! Trigger 点击 → 打开 anchored overlay → overlay 内嵌 Tree 控件 →
//! 选中 Tree 节点 → close overlay + 把选中 label 写到 trigger。

use std::any::Any;

use crate::dom::{
    AlignItems, Cursor, DismissPolicy, Element, FlexDirection, Icon, JustifyContent, Length, NodeData, OverlaySpec,
    RawCommand, WidgetId,
};
use crate::geom::{Corners, Edges, Size};
use crate::widget::controls::tree::{Tree, TreeAction, TreeNode};
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::controls::util::font_spec;
use crate::widget::ctx::{Ctx, OverlayHandle, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, RadiusToken, SizeToken, TextToken};

#[derive(Debug, Clone)]
pub struct TreeSelect {
    pub root: Element,
}

impl TreeSelect {
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, _attrs: &Attrs) -> Self {
        let nodes = vec![
            TreeNode::branch(1, "项目 A", vec![TreeNode::leaf(2, "任务 1")]),
            TreeNode::leaf(3, "项目 B"),
        ];
        Self::build(cx, parent, nodes)
    }

    pub fn build(cx: &mut Ctx<'_>, parent: Element, nodes: Vec<TreeNode>) -> Self {
        let _handle = cx.mount_control(parent, TreeSelectWidget::new(nodes));
        Self { root: _handle.root }
    }
}

pub(crate) struct TreeSelectWidget {
    root: Element,
    label: Element,
    caret: Element,
    tree_nodes: Vec<TreeNode>,
    overlay: Option<OverlayHandle>,
    open: bool,
}

impl TreeSelectWidget {
    fn new(nodes: Vec<TreeNode>) -> Self {
        Self {
            root: Element::default(),
            label: Element::default(),
            caret: Element::default(),
            tree_nodes: nodes,
            overlay: None,
            open: false,
        }
    }

    fn find_label(&self, id: u64) -> Option<String> {
        fn walk(nodes: &[TreeNode], id: u64) -> Option<&TreeNode> {
            for n in nodes {
                if n.id == id {
                    return Some(n);
                }
                if let Some(found) = walk(&n.children, id) {
                    return Some(found);
                }
            }
            None
        }
        walk(&self.tree_nodes, id).map(|n| n.label.to_string())
    }
}

impl Widget for TreeSelectWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Start;
            layout.padding = Edges::new(0.0, 12.0, 0.0, 12.0);
            layout.border = Edges::all(1.0);
            layout.min_height = Length::px(32.0);
            layout.gap = Size::new(4.0, 0.0);
        });
        cx.edit_visual(root, |visual| {
            visual.background = theme.bg(BgToken::Container);
            visual.border_color = theme.border(BorderToken::Level2);
            visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
            visual.cursor = Cursor::Pointer;
        });

        let label = cx.create_child(
            root,
            NodeData::Text {
                content: "请选择".into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.edit_visual(label, |visual| visual.color = theme.text(TextToken::Primary));

        let caret = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::ChevronDown,
                size: theme.px(SizeToken::Icon),
            },
        );
        cx.edit_visual(caret, |visual| visual.color = theme.text(TextToken::Secondary));

        self.root = root;
        self.label = label;
        self.caret = caret;
        root
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. }
                if *key == self.root || *key == self.label || *key == self.caret =>
            {
                if self.open {
                    if let Some(h) = self.overlay.take() {
                        cx.close_overlay(h);
                    }
                    self.open = false;
                } else {
                    let owner = cx.handle_of(self.root).id;
                    let handle = cx.open_overlay_for(
                        owner,
                        OverlaySpec::anchored(self.root)
                            .gap(4.0)
                            .fit_content()
                            .dismiss(DismissPolicy::All),
                    );
                    let _tree = Tree::build(cx, handle.root, self.tree_nodes.clone());
                    self.overlay = Some(handle);
                    self.open = true;
                }
                true
            }
            RawCommand::OverlayDismiss { key, .. } if self.overlay.as_ref().is_some_and(|h| h.key == *key) => {
                if let Some(h) = self.overlay.take() {
                    cx.close_overlay(h);
                }
                self.open = false;
                true
            }
            _ => false,
        }
    }

    fn on_child_action(&mut self, _from: WidgetId, action: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(TreeAction::Selected { id, .. }) = action.downcast_ref::<TreeAction>()
            && let Some(label) = self.find_label(*id)
        {
            cx.set_text(self.label, label.as_str());
            if let Some(h) = self.overlay.take() {
                cx.close_overlay(h);
            }
            self.open = false;
            return true;
        }
        false
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for TreeSelect {
    fn kind(&self) -> &'static str {
        "<TreeSelect>"
    }
    fn node(&self) -> Element {
        self.root
    }
}
