//! `tree_view` 控件。

use super::ctx::Ctx;
use super::theme::{BgToken, FontToken, MiscToken, PaddingLr, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length, NodeData,
    TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::Edges;
use std::sync::Arc;

/// 树节点（保留式版本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    /// 同一棵树内唯一的业务标识。
    pub id: u64,
    /// 显示文案。
    pub label: Arc<str>,
    /// 子节点；空表示叶子。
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

    /// 分支（`children` 为空也显示展开箭头）。
    #[must_use]
    pub fn branch(id: u64, label: impl Into<Arc<str>>, children: Vec<TreeNode>) -> Self {
        Self {
            id,
            label: label.into(),
            children,
        }
    }
}

/// 树：展开/收起直接重建可见行（行是真实节点，增删走 `Ctx`）。
pub struct Tree {
    /// 根节点（`ScrollView`）。
    pub root: Element,
    rows: Vec<TreeRow>,
    nodes: Vec<TreeNode>,
    expanded: std::collections::HashSet<u64>,
    selected: Option<u64>,
    hovered: Option<u64>,
    row_height: f64,
    indent: f64,
}

struct TreeRow {
    row: Element,
    arrow: Option<Element>,
    arrow_glyph: Option<Element>,
    label: Element,
    node_id: u64,
    depth: usize,
}

impl Tree {
    /// 在父节点下建一棵树（默认 240×200、行高 28、缩进 16）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, nodes: Vec<TreeNode>) -> Self {
        let theme = cx.theme_shared();
        let scrollbar = crate::dom::ScrollbarDecl {
            width: 8.0,
            track_color: Some(theme.misc(MiscToken::ScrollTrack)),
            thumb_color: Some(theme.misc(MiscToken::Scrollbar)),
            visibility: crate::dom::ScrollbarVisibility::Auto,
        };
        let root = cx.create_child(
            parent,
            NodeData::Scroll {
                axis: crate::dom::ScrollAxis::Vertical,
                scrollbar,
            },
        );
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        layout.width = Length::px(240.0);
        layout.height = Length::px(200.0);
        visual.background = theme.bg(BgToken::SpecialComponent);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let mut tree = Self {
            root,
            rows: Vec::new(),
            nodes,
            expanded: std::collections::HashSet::new(),
            selected: None,
            hovered: None,
            row_height: 28.0,
            indent: 16.0,
        };
        tree.rebuild(cx);
        tree
    }

    /// 当前可见行数（测试 / 诊断用）。
    #[must_use]
    pub fn visible_rows(&self) -> usize {
        self.rows.len()
    }

    /// 当前选中节点。
    #[must_use]
    pub fn selected(&self) -> Option<u64> {
        self.selected
    }

    /// 第 index 条可见行的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_node(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|row| row.row)
    }

    /// 第 index 条可见行的展开箭头（叶子为 None）。
    #[must_use]
    pub fn arrow_node(&self, index: usize) -> Option<Element> {
        self.rows.get(index).and_then(|row| row.arrow)
    }

    /// 分支是否展开。
    #[must_use]
    pub fn is_expanded(&self, id: u64) -> bool {
        self.expanded.contains(&id)
    }

    /// 点中的是数据行时返回节点 id。
    #[must_use]
    pub fn row_id_at(&self, node: Element) -> Option<u64> {
        self.rows
            .iter()
            .find(|row| row.row == node || row.label == node)
            .map(|row| row.node_id)
    }

    /// 点中的是展开箭头时返回节点 id。
    #[must_use]
    pub fn arrow_id_at(&self, node: Element) -> Option<u64> {
        self.rows
            .iter()
            .find_map(|row| row.arrow.filter(|arrow| *arrow == node).map(|_| row.node_id))
    }

    /// 展开 / 收起：改集合后重建可见行（结构增删）。
    pub fn toggle(&mut self, cx: &mut Ctx<'_>, id: u64) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
        self.rebuild(cx);
    }

    /// 选中某个节点。
    pub fn select(&mut self, cx: &mut Ctx<'_>, id: Option<u64>) {
        self.selected = id;
        self.apply_selection(cx);
    }

    fn rebuild(&mut self, cx: &mut Ctx<'_>) {
        for row in self.rows.drain(..) {
            cx.remove(row.row);
        }
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let mut flat = Vec::new();
        flatten(&self.nodes, &self.expanded, 0, &mut flat);
        for visible in flat {
            let row = cx.create_child(self.root, NodeData::Div);
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(self.row_height);
            layout.padding = Edges::new(0.0, padding + visible.depth as f64 * self.indent, padding, padding);
            visual.cursor = Cursor::Pointer;
            cx.set_layout(row, layout);
            cx.set_visual(row, visual.clone());

            let arrow_pair = visible.has_children.then(|| {
                let arrow = cx.create_child(row, NodeData::Div);
                let mut arrow_layout = LayoutStyle::default();
                let mut arrow_visual = VisualStyle::default();
                arrow_layout.width = Length::px(icon);
                arrow_layout.height = Length::px(icon);
                arrow_layout.justify_content = JustifyContent::Center;
                arrow_layout.align_items = AlignItems::Center;
                arrow_visual.cursor = Cursor::Pointer;
                cx.set_layout(arrow, arrow_layout);
                cx.set_visual(arrow, arrow_visual.clone());
                let glyph = cx.create_child(
                    arrow,
                    NodeData::Icon {
                        icon: if visible.expanded {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        size: icon,
                    },
                );
                let glyph_layout = LayoutStyle::default();
                let mut glyph_visual = VisualStyle::default();
                glyph_visual.color = theme.text(TextToken::Secondary);
                cx.set_layout(glyph, glyph_layout);
                cx.set_visual(glyph, glyph_visual.clone());
                (arrow, glyph)
            });
            let arrow = arrow_pair.map(|(arrow, _)| arrow);
            let arrow_glyph = arrow_pair.map(|(_, glyph)| glyph);

            let label_layout = LayoutStyle::default();

            let mut label_visual = VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label = cx.create_child(
                row,
                NodeData::Text {
                    content: Arc::clone(&visible.label),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label, label_layout);
            cx.set_visual(label, label_visual.clone());

            self.rows.push(TreeRow {
                row,
                arrow,
                arrow_glyph,
                label,
                node_id: visible.id,
                depth: visible.depth,
            });
        }
        self.apply_selection(cx);
    }

    fn apply_selection(&mut self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let padding = theme.px(SizeToken::PaddingLr(PaddingLr::S));
        for row in &self.rows {
            let active = self.selected == Some(row.node_id);
            let hovered = self.hovered == Some(row.node_id);
            let mut layout = LayoutStyle::default();
            let mut visual = VisualStyle::default();
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(self.row_height);
            layout.padding = Edges::new(0.0, padding + row.depth as f64 * self.indent, 0.0, padding);
            visual.cursor = Cursor::Pointer;
            if active {
                // TDesign：选中是浅品牌底 + 主文字色，只有图标用品牌色。
                visual.background = theme.brand(Shade::Light);
                visual.color = theme.text(TextToken::Primary);
            } else {
                visual.color = theme.text(TextToken::Primary);
                if hovered {
                    visual.background = theme.bg(BgToken::ContainerHover);
                }
            }
            cx.set_layout(row.row, layout);
            cx.set_visual(row.row, visual.clone());
            if let Some(glyph) = row.arrow_glyph {
                let mut glyph_visual = VisualStyle::default();
                glyph_visual.color = theme.text(TextToken::Secondary);
                cx.set_visual(glyph, glyph_visual);
            }
        }
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.row_id_at(event.target).or_else(|| self.arrow_id_at(event.target)),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next == self.hovered {
            // 与本控件无关的进出（target 不在任何行上）：放行给后面的控件。
            return if next.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = next;
        self.apply_selection(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建行样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_selection(cx);
    }
}

struct VisibleRow {
    id: u64,
    depth: usize,
    has_children: bool,
    expanded: bool,
    label: Arc<str>,
}

fn flatten(nodes: &[TreeNode], expanded: &std::collections::HashSet<u64>, depth: usize, out: &mut Vec<VisibleRow>) {
    for node in nodes {
        let has_children = !node.children.is_empty();
        let is_expanded = has_children && expanded.contains(&node.id);
        out.push(VisibleRow {
            id: node.id,
            depth,
            has_children,
            expanded: is_expanded,
            label: Arc::clone(&node.label),
        });
        if is_expanded {
            flatten(&node.children, expanded, depth + 1, out);
        }
    }
}
