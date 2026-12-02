//! `tree_view` 控件。
//!
//! 展开集合、选中项与行池是实例的私有事实，但句柄与实例共用同一份状态
//! （`Rc<RefCell<TreeData>>`），因此 `toggle` / `select` 可以直接重排可见行。

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle, Length,
    NodeData, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::Edges;
use crate::widget::ctx::{Ctx, Widget};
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
    /// 是否显示展开箭头。
    ///
    /// 懒加载目录（子项按需拉取）在子项到达前也必须能展开，所以分支身份不能只由
    /// `children` 是否为空推出。
    pub expandable: bool,
}

impl TreeNode {
    /// 叶子。
    #[must_use]
    pub fn leaf(id: u64, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            children: Vec::new(),
            expandable: false,
        }
    }

    /// 分支。
    #[must_use]
    pub fn branch(id: u64, label: impl Into<Arc<str>>, children: Vec<TreeNode>) -> Self {
        Self {
            id,
            label: label.into(),
            children,
            expandable: true,
        }
    }

    /// 懒加载分支：先给箭头，子项由后续 `Tree::set_nodes` 补上。
    #[must_use]
    pub fn lazy(id: u64, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            children: Vec::new(),
            expandable: true,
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

/// 一行固定节点。
#[derive(Debug, Clone, Copy)]
pub(crate) struct TreeRow {
    id: u64,
    row: Element,
    arrow: Option<Element>,
    glyph: Option<Element>,
    label: Element,
}

/// 树的全部跨帧事实：数据、行池与交互态。
#[derive(Debug)]
pub(crate) struct TreeData {
    nodes: Vec<TreeNode>,
    rows: Vec<TreeRow>,
    expanded: HashSet<u64>,
    selected: Option<u64>,
    hovered: Option<u64>,
    /// 节点集被换过，等控件自己的 `tick` 对齐行池。
    ///
    /// 行是控件私有结构：增删必须用控件自己的 `Ctx`（`take_owners` 才不会把它
    /// 当成"被删子树里的控件"而卸载），所以句柄只登记脏位。
    dirty: bool,
}

/// 树值句柄。
#[derive(Debug, Clone)]
pub struct Tree {
    /// 根节点（`ScrollView`）。
    pub root: Element,
    data: Rc<RefCell<TreeData>>,
}

super::util::impl_widget_handle!(Tree);

pub(crate) struct TreeWidget {
    root: Element,
    data: Rc<RefCell<TreeData>>,
}

impl Tree {
    /// 在父节点下建一棵树。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, nodes: Vec<TreeNode>) -> Self {
        let data = Rc::new(RefCell::new(TreeData {
            nodes,
            rows: Vec::new(),
            expanded: HashSet::new(),
            selected: None,
            hovered: None,
            dirty: false,
        }));
        let handle = cx.mount_control(parent, TreeWidget::new(Rc::clone(&data)));
        let root = handle.root;
        Self { root, data }
    }

    /// 某节点的行根。
    #[must_use]
    pub fn row_of(&self, id: u64) -> Option<Element> {
        self.data
            .borrow()
            .rows
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.row)
    }

    /// 某节点的展开箭头（叶子为 `None`）。
    #[must_use]
    pub fn arrow_of(&self, id: u64) -> Option<Element> {
        self.data
            .borrow()
            .rows
            .iter()
            .find(|row| row.id == id)
            .and_then(|row| row.arrow)
    }

    /// 展开 / 收起。
    pub fn toggle(&self, cx: &mut Ctx<'_>, id: u64) {
        let mut data = self.data.borrow_mut();
        if !data.expanded.remove(&id) {
            data.expanded.insert(id);
        }
        rebuild(cx, self.root, &mut data, true);
    }

    /// 选中某节点。
    pub fn select(&self, cx: &mut Ctx<'_>, id: Option<u64>) {
        let mut data = self.data.borrow_mut();
        data.selected = id;
        apply_selection(cx, &data);
    }

    /// 替换整棵树的数据：下一帧由控件自己对齐行池（按 id 复用、补建、删除）。
    ///
    /// 展开集合与选中项按 id 保留；id 消失时一并清掉。
    pub fn set_nodes(&self, nodes: Vec<TreeNode>) {
        let mut data = self.data.borrow_mut();
        if data.nodes == nodes {
            return;
        }
        data.nodes = nodes;
        data.dirty = true;
    }
}

/// 把行池对齐到当前节点集：复用同 id 的行、补建新行、删除消失的行。
fn reconcile_rows(cx: &mut Ctx<'_>, root: Element, data: &mut TreeData) {
    let mut flat = Vec::new();
    flatten_all(&data.nodes, 0, &mut flat);

    let mut old = std::mem::take(&mut data.rows);
    let mut rows = Vec::with_capacity(flat.len());
    for meta in &flat {
        let existing = old
            .iter()
            .position(|row| row.id == meta.id)
            .map(|index| old.remove(index));
        let row = match existing {
            // 箭头是结构化零件：叶子与分支互转时整行重造。
            Some(row) if row.arrow.is_some() == meta.has_children => row,
            Some(row) => {
                cx.remove(row.row);
                create_row(cx, root, meta)
            }
            None => create_row(cx, root, meta),
        };
        cx.set_text(row.label, Arc::clone(&meta.label));
        rows.push(row);
    }
    for row in &old {
        cx.remove(row.row);
    }

    data.rows = rows;
    let ids: HashSet<u64> = data.rows.iter().map(|row| row.id).collect();
    data.expanded.retain(|id| ids.contains(id));
    data.selected = data.selected.filter(|id| ids.contains(id));
    data.hovered = data.hovered.filter(|id| ids.contains(id));
    rebuild(cx, root, data, true);
}

fn create_row(cx: &mut Ctx<'_>, root: Element, meta: &VisibleRow) -> TreeRow {
    let theme = cx.theme_shared();
    let icon = theme.px(SizeToken::Icon);
    let row = cx.create_child(root, NodeData::Div);
    let (arrow, glyph) = if meta.has_children {
        let arrow = cx.create_child(row, NodeData::Div);
        cx.edit_layout(arrow, |layout| {
            layout.width = Length::px(icon);
            layout.height = Length::px(icon);
            layout.justify_content = JustifyContent::Center;
            layout.align_items = AlignItems::Center;
        });
        cx.edit_visual(arrow, |visual| visual.cursor = Cursor::Pointer);
        let glyph = cx.create_child(
            arrow,
            NodeData::Icon {
                icon: if meta.expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                size: icon,
            },
        );
        cx.set_layout(glyph, LayoutStyle::default());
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
    TreeRow {
        id: meta.id,
        row,
        arrow,
        glyph,
        label,
    }
}

fn row_index(data: &TreeData, node: Element) -> Option<usize> {
    data.rows
        .iter()
        .position(|row| row.row == node || row.label == node || row.arrow == Some(node))
}

fn rebuild(cx: &mut Ctx<'_>, root: Element, data: &mut TreeData, reorder: bool) {
    let mut visible = Vec::new();
    flatten(&data.nodes, &data.expanded, 0, &mut visible);
    let theme = cx.theme_shared();
    let icon = theme.px(SizeToken::Icon);
    let row_height = 28.0;
    let indent = 16.0;

    for row in &data.rows {
        cx.edit_layout(row.row, |layout| layout.display = Display::None);
    }
    for (position, meta) in visible.iter().enumerate() {
        let Some(row) = data.rows.iter().find(|row| row.id == meta.id).copied() else {
            continue;
        };
        if reorder {
            cx.append(root, row.row);
        }
        cx.edit_layout(row.row, |layout| {
            layout.display = Display::Flex;
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.height = Length::px(row_height);
            layout.padding = Edges::new(
                0.0,
                theme.px(SizeToken::PaddingLr(PaddingLr::S)) + meta.depth as f64 * indent,
                0.0,
                theme.px(SizeToken::PaddingLr(PaddingLr::S)),
            );
        });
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
        let _ = position;
    }
    apply_selection(cx, data);
}

fn apply_selection(cx: &mut Ctx<'_>, data: &TreeData) {
    let theme = cx.theme_shared();
    let primary = theme.text(TextToken::Primary);
    let secondary = theme.text(TextToken::Secondary);
    let hover = theme.bg(BgToken::ContainerHover);
    let active = theme.brand(Shade::Light);
    for row in &data.rows {
        let selected = data.selected == Some(row.id);
        let hovered = data.hovered == Some(row.id);
        cx.edit_visual(row.row, |visual| {
            visual.cursor = Cursor::Pointer;
            visual.background = if selected {
                active
            } else if hovered {
                hover
            } else {
                crate::geom::Color::TRANSPARENT
            };
            visual.color = primary;
        });
        if let Some(glyph) = row.glyph {
            cx.edit_visual(glyph, |visual| visual.color = secondary);
        }
    }
}

impl TreeWidget {
    fn new(data: Rc<RefCell<TreeData>>) -> Self {
        Self {
            root: Element::default(),
            data,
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
        let background = theme.bg(BgToken::SpecialComponent);
        cx.edit_layout(root, |layout| {
            layout.width = Length::px(240.0);
            layout.height = Length::px(200.0);
        });
        cx.edit_visual(root, |visual| visual.background = background);

        let mut flat = Vec::new();
        flatten_all(&self.data.borrow().nodes, 0, &mut flat);
        let mut rows = Vec::with_capacity(flat.len());
        for meta in &flat {
            rows.push(create_row(cx, root, meta));
        }
        self.root = root;
        {
            let mut data = self.data.borrow_mut();
            data.rows = rows;
            rebuild(cx, root, &mut data, false);
        }
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => {
                let data = self.data.borrow();
                row_index(&data, event.target).map(|index| data.rows[index].id)
            }
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let changed = {
            let mut data = self.data.borrow_mut();
            if data.hovered == next {
                false
            } else {
                data.hovered = next;
                true
            }
        };
        if changed {
            let data = self.data.borrow();
            apply_selection(cx, &data);
        }
        EventFlow::Pass
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        let mut data = self.data.borrow_mut();
        let Some(index) = row_index(&data, *key) else {
            return false;
        };
        let row = data.rows[index];
        if row.arrow == Some(*key) {
            if !data.expanded.remove(&row.id) {
                data.expanded.insert(row.id);
            }
            rebuild(cx, self.root, &mut data, true);
            cx.notify_parent(TreeAction::Toggled(row.id));
            return true;
        }
        data.selected = Some(row.id);
        apply_selection(cx, &data);
        cx.notify_parent(TreeAction::Selected(row.id));
        true
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let data = self.data.borrow();
        apply_selection(cx, &data);
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        let pending = {
            let mut data = self.data.borrow_mut();
            std::mem::take(&mut data.dirty)
        };
        if !pending {
            return;
        }
        let mut data = self.data.borrow_mut();
        reconcile_rows(cx, self.root, &mut data);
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
        let has_children = node.expandable || !node.children.is_empty();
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
            has_children: node.expandable || !node.children.is_empty(),
            expanded: false,
        });
        flatten_all(&node.children, depth + 1, out);
    }
}
