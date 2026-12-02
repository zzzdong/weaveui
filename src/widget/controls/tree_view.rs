//! `tree_view` 控件。

use std::any::Any;
use std::collections::HashSet;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length,
    NodeData, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::Edges;
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{BgToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};

/// 树节点（保留式版本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    /// 同一棵树内唯一的业务标识。
    pub id: u64,
    /// 显示文案。
    pub label: Arc<str>,
    /// 子节点。
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// 叶子。
    #[must_use]
    pub fn leaf(id: u64, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            children: Vec::new(),
        }
    }

    /// 分支。
    #[must_use]
    pub fn branch(id: u64, label: impl Into<Arc<str>>, children: Vec<TreeNode>) -> Self {
        Self {
            id,
            label: label.into(),
            children,
        }
    }
}

/// 树向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeAction {
    /// 展开 / 收起了某节点。
    Toggled(u64),
    /// 选中了某节点。
    Selected(u64),
}

/// 树值句柄。
#[derive(Debug, Clone)]
pub struct Tree {
    id: WidgetId,
    /// 根节点（`ScrollView`）。
    pub root: Element,
    rows: Vec<(u64, Element, Option<Element>)>,
}

enum TreeMsg {
    Toggle(u64),
    Select(Option<u64>),
}

struct TreeRow {
    id: u64,
    row: Element,
    arrow: Option<Element>,
    glyph: Option<Element>,
    label: Element,
}

pub(crate) struct TreeWidget {
    root: Element,
    nodes: Vec<TreeNode>,
    rows: Vec<TreeRow>,
    expanded: HashSet<u64>,
    selected: Option<u64>,
    hovered: Option<u64>,
    row_height: f64,
    indent: f64,
}

impl Tree {
    /// 在父节点下建一棵树。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, nodes: Vec<TreeNode>) -> Self {
        let ids = all_ids(&nodes);
        let handle = cx.mount_control(parent, TreeWidget::new(nodes));
        let root = handle.root;
        let children = cx.node(root).expect("树根节点存在").child_nodes();
        let rows = ids
            .into_iter()
            .zip(children.iter())
            .map(|(id, row)| {
                let arrow = cx
                    .node(*row)
                    .and_then(|node| node.child_nodes().first().copied())
                    .filter(|_| false);
                (id, *row, arrow)
            })
            .collect::<Vec<_>>();
        // 箭头节点由控件在 build 时按子节点存在性创建；句柄从行首子节点重新取。
        let rows = rows
            .into_iter()
            .map(|(id, row, _)| {
                let first = cx.node(row).and_then(|node| node.child_nodes().first().copied());
                let arrow = first.filter(|node| cx.node(*node).is_some_and(|n| !n.child_nodes().is_empty()));
                (id, row, arrow)
            })
            .collect();
        Self {
            id: handle.id,
            root,
            rows,
        }
    }

    /// 某节点的行根。
    #[must_use]
    pub fn row_of(&self, id: u64) -> Option<Element> {
        self.rows
            .iter()
            .find(|(node, _, _)| *node == id)
            .map(|(_, row, _)| *row)
    }

    /// 某节点的展开箭头（叶子为 `None`）。
    #[must_use]
    pub fn arrow_of(&self, id: u64) -> Option<Element> {
        self.rows
            .iter()
            .find(|(node, _, _)| *node == id)
            .and_then(|(_, _, arrow)| *arrow)
    }

    /// 展开 / 收起。
    pub fn toggle(&self, cx: &mut Ctx<'_>, id: u64) {
        cx.tell(self.id, TreeMsg::Toggle(id));
    }

    /// 选中某节点。
    pub fn select(&self, cx: &mut Ctx<'_>, id: Option<u64>) {
        cx.tell(self.id, TreeMsg::Select(id));
    }
}

fn all_ids(nodes: &[TreeNode]) -> Vec<u64> {
    let mut out = Vec::new();
    fn walk(nodes: &[TreeNode], out: &mut Vec<u64>) {
        for node in nodes {
            out.push(node.id);
            walk(&node.children, out);
        }
    }
    walk(nodes, &mut out);
    out
}

impl TreeWidget {
    fn new(nodes: Vec<TreeNode>) -> Self {
        Self {
            root: Element::default(),
            nodes,
            rows: Vec::new(),
            expanded: HashSet::new(),
            selected: None,
            hovered: None,
            row_height: 28.0,
            indent: 16.0,
        }
    }

    fn row_index(&self, node: Element) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.row == node || row.label == node || row.arrow == Some(node))
    }

    fn rebuild(&mut self, cx: &mut Ctx<'_>, reorder: bool) {
        let mut visible = Vec::new();
        flatten(&self.nodes, &self.expanded, 0, &mut visible);
        let order: Vec<u64> = visible.iter().map(|row| row.id).collect();

        for row in &self.rows {
            let mut hidden = LayoutStyle::default();
            hidden.display = Display::None;
            cx.set_layout(row.row, hidden);
        }
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        for (position, id) in order.iter().enumerate() {
            let Some(row) = self.rows.iter().find(|row| row.id == *id) else {
                continue;
            };
            let meta = &visible[position];
            if reorder {
                cx.append(self.root, row.row);
            }
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(self.row_height);
            layout.padding = Edges::new(
                0.0,
                theme.px(SizeToken::PaddingLr(PaddingLr::S)) + meta.depth as f64 * self.indent,
                0.0,
                theme.px(SizeToken::PaddingLr(PaddingLr::S)),
            );
            visual.cursor = Cursor::Pointer;
            cx.set_layout(row.row, layout);
            cx.set_visual(row.row, visual);
            if let Some(glyph) = row.glyph {
                cx.set_data(
                    glyph,
                    NodeData::Icon {
                        icon: if meta.expanded {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        size: icon,
                    },
                );
            }
        }
        self.apply_selection(cx);
    }

    fn apply_selection(&mut self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        for row in &self.rows {
            let active = self.selected == Some(row.id);
            let hovered = self.hovered == Some(row.id);
            let mut visual = VisualStyle::default();
            visual.cursor = Cursor::Pointer;
            if active {
                visual.background = theme.brand(Shade::Light);
                visual.color = theme.text(TextToken::Primary);
            } else {
                visual.color = theme.text(TextToken::Primary);
                if hovered {
                    visual.background = theme.bg(BgToken::ContainerHover);
                }
            }
            cx.set_visual(row.row, visual);
            if let Some(glyph) = row.glyph {
                let mut glyph_visual = VisualStyle::default();
                glyph_visual.color = theme.text(TextToken::Secondary);
                cx.set_visual(glyph, glyph_visual);
            }
        }
    }
}

impl Widget for TreeWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let scrollbar = crate::dom::ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: crate::dom::ScrollbarVisibility::Auto,
        };
        let root = cx.create(NodeData::Scroll {
            axis: crate::dom::ScrollAxis::Vertical,
            scrollbar,
        });
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(200.0);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);

        let mut flat = Vec::new();
        flatten_all(&self.nodes, 0, &mut flat);
        let icon = theme.px(SizeToken::Icon);
        for meta in flat {
            let row = cx.create_child(root, NodeData::Div);
            let (arrow, glyph) = if meta.has_children {
                let arrow = cx.create_child(row, NodeData::Div);
                let mut arrow_layout = LayoutStyle::default();
                let mut arrow_visual = VisualStyle::default();
                arrow_layout.width = Length::px(icon);
                arrow_layout.height = Length::px(icon);
                arrow_layout.justify_content = JustifyContent::Center;
                arrow_layout.align_items = AlignItems::Center;
                arrow_visual.cursor = Cursor::Pointer;
                cx.set_layout(arrow, arrow_layout);
                cx.set_visual(arrow, arrow_visual);
                let glyph = cx.create_child(
                    arrow,
                    NodeData::Icon {
                        icon: Icon::ChevronRight,
                        size: icon,
                    },
                );
                cx.set_layout(glyph, LayoutStyle::default());
                cx.set_visual(glyph, VisualStyle::default());
                (Some(arrow), Some(glyph))
            } else {
                (None, None)
            };
            let mut label_visual = VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(&meta.label),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label, LayoutStyle::default());
            cx.set_visual(label, label_visual);
            self.rows.push(TreeRow {
                id: meta.id,
                row,
                arrow,
                glyph,
                label,
            });
        }
        self.root = root;
        self.rebuild(cx, false);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.row_index(event.target).map(|index| self.rows[index].id),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_selection(cx);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        let Some(index) = self.row_index(*key) else {
            return false;
        };
        let row = &self.rows[index];
        if row.arrow == Some(*key) {
            let id = row.id;
            if !self.expanded.remove(&id) {
                self.expanded.insert(id);
            }
            self.rebuild(cx, true);
            cx.notify_parent(TreeAction::Toggled(id));
            return true;
        }
        let id = row.id;
        self.selected = Some(id);
        self.apply_selection(cx);
        cx.notify_parent(TreeAction::Selected(id));
        true
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_selection(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<TreeMsg>() else {
            return false;
        };
        match msg {
            TreeMsg::Toggle(id) => {
                if !self.expanded.remove(id) {
                    self.expanded.insert(*id);
                }
                self.rebuild(cx, true);
            }
            TreeMsg::Select(id) => {
                self.selected = *id;
                self.apply_selection(cx);
            }
        }
        true
    }
}

struct VisibleRow {
    id: u64,
    depth: usize,
    label: Arc<str>,
    has_children: bool,
    expanded: bool,
}

fn flatten(nodes: &[TreeNode], expanded: &HashSet<u64>, depth: usize, out: &mut Vec<VisibleRow>) {
    for node in nodes {
        let has_children = !node.children.is_empty();
        let is_expanded = has_children && expanded.contains(&node.id);
        out.push(VisibleRow {
            id: node.id,
            depth,
            label: Arc::clone(&node.label),
            has_children,
            expanded: is_expanded,
        });
        if is_expanded {
            flatten(&node.children, expanded, depth + 1, out);
        }
    }
}

fn flatten_all(nodes: &[TreeNode], depth: usize, out: &mut Vec<VisibleRow>) {
    for node in nodes {
        out.push(VisibleRow {
            id: node.id,
            depth,
            label: Arc::clone(&node.label),
            has_children: !node.children.is_empty(),
            expanded: false,
        });
        flatten_all(&node.children, depth + 1, out);
    }
}
