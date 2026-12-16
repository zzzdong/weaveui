//! `tree_view` 控件。
//!
//! 展开集合、选中项与行池是实例的私有事实，但句柄与实例共用同一份状态
//! （`Rc<RefCell<TreeData>>`），因此 `toggle` / `select` 可以直接重排可见行。
//!
//! 同时内置拖放：可拖动行由 `TreeNode.dragable` 标记，放置目标支持文件夹节点
//! 和根级（Scroll root）。Tree 内部自己做节点移动 + DOM 对齐，再通过
//! `TreeAction::Dropped` 通知宿主持久化。

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Display, DragPayload, Element, EventFlow, FlexDirection, Icon, JustifyContent, LayoutStyle,
    Length, NodeData, RawCommand, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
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
    /// 行首类型图标（文件夹 / 文件 / 终端……）。
    ///
    /// 用 `None` 表示不画。对分支节点可设为 `Some(Icon::Folder)`，叶子节点可设为
    /// `Some(Icon::Named("file"))` 之类。
    pub glyph: Option<Icon>,
    /// 该行能否作为拖动源。默认 `false`，调用方按需开启。
    pub dragable: bool,
}

impl TreeNode {
    /// 叶子（不可拖、无图标）。
    #[must_use]
    pub fn leaf(id: u64, label: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            label: label.into(),
            children: Vec::new(),
            expandable: false,
            glyph: None,
            dragable: false,
        }
    }

    /// 分支（不可拖、无图标）。
    #[must_use]
    pub fn branch(id: u64, label: impl Into<Arc<str>>, children: Vec<TreeNode>) -> Self {
        Self {
            id,
            label: label.into(),
            children,
            expandable: true,
            glyph: None,
            dragable: false,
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
            glyph: None,
            dragable: false,
        }
    }

    // ---- 带图标 / 可拖曳的构建器 -------------------------------------------

    /// 叶子，带可选类型图标和可拖曳标记。
    #[must_use]
    pub fn leaf_ex(id: u64, label: impl Into<Arc<str>>, glyph: Option<Icon>, dragable: bool) -> Self {
        Self {
            id,
            label: label.into(),
            children: Vec::new(),
            expandable: false,
            glyph,
            dragable,
        }
    }

    /// 分支，带可选类型图标和可拖曳标记。
    #[must_use]
    pub fn branch_ex(
        id: u64,
        label: impl Into<Arc<str>>,
        children: Vec<TreeNode>,
        glyph: Option<Icon>,
        dragable: bool,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            children,
            expandable: true,
            glyph,
            dragable,
        }
    }

    /// 懒加载分支，带可选类型图标和可拖曳标记。
    #[must_use]
    pub fn lazy_ex(id: u64, label: impl Into<Arc<str>>, glyph: Option<Icon>, dragable: bool) -> Self {
        Self {
            id,
            label: label.into(),
            children: Vec::new(),
            expandable: true,
            glyph,
            dragable,
        }
    }

    // ---- Builder 风格链式 ---------------------------------------------------

    /// 设置类型图标。
    #[must_use]
    pub fn with_glyph(mut self, glyph: Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// 开启拖曳。
    #[must_use]
    pub fn with_dragable(mut self) -> Self {
        self.dragable = true;
        self
    }
}

/// 树向宿主报告的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeAction {
    /// 展开 / 收起了某节点。
    Toggled(u64),
    /// 选中了某节点。
    Selected {
        /// 选中节点的 id。
        id: u64,
        /// 这次点击的连击次数（1 = 单击，上限 3）。
        ///
        /// 双击语义（打开会话、重命名……）直接按它判断，不要宿主自己计时。
        clicks: u8,
    },
    /// 拖放完成：`source` 被放进了 `target_parent` 下（`None` 表示根级）。
    ///
    /// Tree 内部已经同步好 `nodes` 结构和 DOM 对齐，宿主只需更新自己的持久化数据。
    Dropped {
        /// 被拖动节点的 id。
        source: u64,
        /// 目标父节点（`None` = 根级）。
        target_parent: Option<u64>,
    },
}

/// 一行固定节点。
#[derive(Debug, Clone, Copy)]
pub(crate) struct TreeRow {
    id: u64,
    row: Element,
    /// 箭头容器（只有 expandable 节点才有）。
    arrow: Option<Element>,
    /// 箭头图标（Chevron），挂在 `arrow` 下。
    arrow_glyph: Option<Element>,
    /// 类型图标（Folder / File ……），可选，独立于箭头。
    type_glyph: Option<Element>,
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
    /// 行主体是否等价于展开开关（见 [`Tree::set_toggle_on_row_click`]）。
    toggle_on_row_click: bool,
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
            toggle_on_row_click: false,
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

    /// 某节点当前是否展开。
    ///
    /// 展开集合是 Tree 的私有事实（`set_nodes` 按 id 保留），宿主不必再存一份。
    #[must_use]
    pub fn is_expanded(&self, id: u64) -> bool {
        self.data.borrow().expanded.contains(&id)
    }

    /// 当前展开节点集合（按 id 升序）。
    ///
    /// 展开态的唯一真源在 Tree 内部；宿主需要持久化或比较时读这里，
    /// 不要另存一份镜像。
    #[must_use]
    pub fn expanded_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.data.borrow().expanded.iter().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// 整体替换展开集合并重建可见行。
    ///
    /// 只保留仍存在的节点 id；用于恢复持久化的展开态或一次性折叠 / 展开多级目录。
    pub fn set_expanded(&self, cx: &mut Ctx<'_>, ids: &[u64]) {
        let mut data = self.data.borrow_mut();
        let known: HashSet<u64> = data.rows.iter().map(|row| row.id).collect();
        data.expanded = ids.iter().copied().filter(|id| known.contains(id)).collect();
        rebuild(cx, self.root, &mut data, true);
    }

    /// 行主体单击是否等价于展开开关。
    ///
    /// 默认 `false`（TDesign 语义：箭头展开、行主体只选中）。打开后行主体仍然选中并上报
    /// [`TreeAction::Selected`]，**可展开节点**再额外翻 `expanded`、追加一条
    /// [`TreeAction::Toggled`]；叶子节点行为不变。
    ///
    /// 需要"整行点一下就开合"的场景（目录树、文件浏览器）打开它，而不是在宿主的
    /// `PointerDown` 里重做行命中判定 + 二次 `toggle`。
    pub fn set_toggle_on_row_click(&self, on: bool) {
        self.data.borrow_mut().toggle_on_row_click = on;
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

// ---------------------------------------------------------------------------
// 行池对齐 & 行构造
// ---------------------------------------------------------------------------

/// 把行池对齐到当前节点集：复用同 id 的行、补建新行、删除消失的行。
fn reconcile_rows(cx: &mut Ctx<'_>, root: Element, data: &mut TreeData) {
    let mut flat = Vec::new();
    flatten_all(&data.nodes, 0, &mut flat);

    // 预先按 id 建映射：把"每个 meta 对整个 old Vec 做 O(n) 查找 + remove"
    // 降到 O(n) 建表 + O(1) 取，整体从 O(n²) 变 O(n)。
    let old = std::mem::take(&mut data.rows);
    let mut old_by_id: std::collections::HashMap<u64, TreeRow> = old.into_iter().map(|row| (row.id, row)).collect();

    let mut rows = Vec::with_capacity(flat.len());
    for meta in &flat {
        let existing = old_by_id.remove(&meta.id);
        let row = match existing {
            // 箭头是结构化零件：叶子与分支互转时整行重造。
            // 类型图标变化也需要重造（Element 类型图标在 create_row 里写入，
            // 不像 Chevron 那样在 rebuild 里 set_data 更新）。
            Some(row) if row.arrow_glyph.is_some() == meta.has_children => {
                // arrow 状态一致，复用——但如果 type_glyph 与 meta.glyph 对不上，重建
                let existing_glyph = row.type_glyph.is_some();
                let new_glyph = meta.glyph.is_some();
                if existing_glyph != new_glyph {
                    cx.remove(row.row);
                    create_row(cx, root, meta)
                } else {
                    row
                }
            }
            Some(row) => {
                cx.remove(row.row);
                create_row(cx, root, meta)
            }
            None => create_row(cx, root, meta),
        };
        cx.set_text(row.label, Arc::clone(&meta.label));
        rows.push(row);
    }
    // 没有被复用的旧行都要删掉。
    for row in old_by_id.into_values() {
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
    let (arrow, arrow_glyph) = if meta.has_children {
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
    let type_glyph = meta.glyph.map(|icon_type| {
        let el = cx.create_child(
            row,
            NodeData::Icon {
                icon: icon_type,
                size: icon,
            },
        );
        let mut layout = LayoutStyle::default();
        layout.margin.right = 4.0;
        cx.set_layout(el, layout);
        el
    });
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
        arrow_glyph,
        type_glyph,
        label,
    }
}

fn row_index(data: &TreeData, node: Element) -> Option<usize> {
    data.rows
        .iter()
        .position(|row| row.row == node || row.label == node || row.arrow == Some(node) || row.type_glyph == Some(node))
}

fn rebuild(cx: &mut Ctx<'_>, root: Element, data: &mut TreeData, reorder: bool) {
    let mut visible = Vec::new();
    flatten(&data.nodes, &data.expanded, 0, &mut visible);
    let theme = cx.theme_shared();
    let icon = theme.px(SizeToken::Icon);
    let row_height = 34.0;
    let indent = 16.0;

    for row in &data.rows {
        cx.edit_layout(row.row, |layout| layout.display = Display::None);
    }
    for meta in visible.iter() {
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
        if let Some(glyph) = row.arrow_glyph {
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
        if let Some(glyph) = row.arrow_glyph {
            cx.edit_visual(glyph, |visual| visual.color = secondary);
        }
        if let Some(glyph) = row.type_glyph {
            cx.edit_visual(glyph, |visual| visual.color = secondary);
        }
    }
}

// ---------------------------------------------------------------------------
// 节点移动（带环检测）
// ---------------------------------------------------------------------------

/// 把 `source_id` 从当前父节点下移到 `target_parent_id` 下（`None` = 根级）。
/// 返回是否成功；失败原因包括：找不到 source、自拖、环检测（不能拖到自己的后代里）。
fn move_node(nodes: &mut Vec<TreeNode>, source_id: u64, target_parent_id: Option<u64>) -> bool {
    // 1. 自拖
    if target_parent_id == Some(source_id) {
        return false;
    }

    // 2. 先只读校验源 / 目标与环路，再动结构：失败时不能把源节点摘掉后丢掉。
    let Some(source) = TreeWidget::find_node(nodes, source_id) else {
        return false;
    };
    if let Some(tp) = target_parent_id
        && (tp == source_id || is_descendant(source, tp) || TreeWidget::find_node(nodes, tp).is_none())
    {
        return false;
    }

    // 3. 校验通过后再摘除并插入。
    let Some(source) = take_node(nodes, source_id) else {
        return false;
    };

    // 4. 插入到目标父节点或根级
    match target_parent_id {
        None => {
            nodes.push(source);
            true
        }
        Some(tp) => insert_child(nodes, tp, source),
    }
}

/// 从 `nodes` 及其后代中取出 `id` 对应的节点（同时从父 children 里移除）。
fn take_node(nodes: &mut Vec<TreeNode>, id: u64) -> Option<TreeNode> {
    let (_, _, found) = take_node_inner(nodes, id);
    found
}

/// 返回 (是否删除了、删除位置、取出的节点)。找到但位置不对时用 None 占位。
fn take_node_inner(nodes: &mut Vec<TreeNode>, id: u64) -> (bool, usize, Option<TreeNode>) {
    for i in 0..nodes.len() {
        if nodes[i].id == id {
            return (true, i, Some(nodes.remove(i)));
        }
        let (found_at_root, pos, found) = take_node_inner(&mut nodes[i].children, id);
        if found_at_root {
            nodes[i].children.remove(pos);
            return (true, pos, found);
        }
    }
    (false, 0, None)
}

/// 把 `child` 插进 `nodes` 树中 `target_id` 的 children 末尾。
fn insert_child(nodes: &mut [TreeNode], target_id: u64, child: TreeNode) -> bool {
    let Some(target) = find_node_mut(nodes, target_id) else {
        return false;
    };
    target.children.push(child);
    true
}

/// 可写查找：返回 id 对应节点的可变引用。
fn find_node_mut(nodes: &mut [TreeNode], id: u64) -> Option<&mut TreeNode> {
    for node in nodes.iter_mut() {
        if node.id == id {
            return Some(node);
        }
        if let Some(deep) = find_node_mut(&mut node.children, id) {
            return Some(deep);
        }
    }
    None
}

/// 检查 `candidate_id` 是否是 `ancestor` 的某个后代（含自身）。
fn is_descendant(ancestor: &TreeNode, candidate_id: u64) -> bool {
    if ancestor.id == candidate_id {
        return true;
    }
    ancestor.children.iter().any(|c| is_descendant(c, candidate_id))
}

// ---------------------------------------------------------------------------
// Widget impl
// ---------------------------------------------------------------------------

impl TreeWidget {
    fn new(data: Rc<RefCell<TreeData>>) -> Self {
        Self {
            root: Element::default(),
            data,
        }
    }

    /// 根据 payload 解析出 source 节点 id。
    fn parse_payload(payload: &DragPayload) -> Option<u64> {
        match payload {
            DragPayload::Text(t) => t.strip_prefix("tree-node:").and_then(|s| s.parse::<u64>().ok()),
            DragPayload::NodeId(_) | DragPayload::Url(_) | DragPayload::File(_) => None,
        }
    }

    /// 反查 Element → 节点 id（行根 / 箭头 / 类型图标 / 文本都算行内）。
    fn node_id_for(data: &TreeData, node: Element) -> Option<u64> {
        data.rows
            .iter()
            .find(|row| {
                row.row == node
                    || row.label == node
                    || row.arrow == Some(node)
                    || row.arrow_glyph == Some(node)
                    || row.type_glyph == Some(node)
            })
            .map(|row| row.id)
    }

    /// 找到给定 id 对应的 TreeNode（只读）。
    fn find_node(nodes: &[TreeNode], id: u64) -> Option<&TreeNode> {
        for node in nodes {
            if node.id == id {
                return Some(node);
            }
            if let Some(deep) = Self::find_node(&node.children, id) {
                return Some(deep);
            }
        }
        None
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

    fn drag_payload_at(&self, node: Element) -> Option<DragPayload> {
        let data = self.data.borrow();
        let id = Self::node_id_for(&data, node)?;
        let node_def = Self::find_node(&data.nodes, id)?;
        if !node_def.dragable {
            return None;
        }
        Some(DragPayload::text(format!("tree-node:{id}")))
    }

    fn accepts_drop_at(&self, node: Element, payload: &DragPayload) -> bool {
        // payload 必须是本控件发出的 tree-node:id 形式（跨 widget 可以扩展）
        let Some(source_id) = Self::parse_payload(payload) else {
            return false;
        };
        let data = self.data.borrow();

        // 根级：target_parent = None
        if node == self.root {
            return source_id != u64::MAX; // 仅占位，下方会用更精确判断
        }

        let Some(target_id) = Self::node_id_for(&data, node) else {
            return false;
        };

        // 自拖
        if source_id == target_id {
            return false;
        }

        // 环检测：target 不能是 source 的后代
        let Some(source_node) = Self::find_node(&data.nodes, source_id) else {
            return false;
        };
        if is_descendant(source_node, target_id) {
            return false;
        }

        // 只能接受能容纳子节点的目标（expandable 或已有 children）
        let Some(target_node) = Self::find_node(&data.nodes, target_id) else {
            return false;
        };
        target_node.expandable || !target_node.children.is_empty()
    }

    fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        // --- Drop 命令优先 ------------------------------------------------------
        if let RawCommand::Drop {
            target: _,
            key,
            source: _,
            source_key: _,
            payload,
            x: _,
            y: _,
        } = command
        {
            let Some(source_id) = Self::parse_payload(payload) else {
                return false;
            };
            let mut data = self.data.borrow_mut();

            // 反查 target
            let target_parent = if *key == self.root {
                None
            } else {
                Self::node_id_for(&data, *key)
            };

            // Tree 自身 accepts_drop_at 里已经做了合法性校验；这里直接 move
            let Some(source_node) = Self::find_node(&data.nodes, source_id).cloned() else {
                return false;
            };
            let is_self_or_desc = target_parent.is_some_and(|tp| tp == source_id || is_descendant(&source_node, tp));
            if is_self_or_desc {
                return false;
            }
            if !move_node(&mut data.nodes, source_id, target_parent) {
                return false;
            }

            // 对齐 DOM：行池需要重建，因为结构变了
            let new_parent_expand = target_parent.is_none_or(|tp| {
                // 把新父节点标记为展开，让拖进去的东西立即可见
                Self::find_node(&data.nodes, tp)
                    .map(|pn| pn.expandable || !pn.children.is_empty())
                    .unwrap_or(false)
            });
            if let Some(tp) = target_parent
                && new_parent_expand
            {
                data.expanded.insert(tp);
            }
            // 根级 drop 不需要展开态处理

            reconcile_rows(cx, self.root, &mut data);
            cx.notify_parent(TreeAction::Dropped {
                source: source_id,
                target_parent,
            });
            return true;
        }

        // --- Click 命令 --------------------------------------------------------
        let RawCommand::Click {
            key: Some(key), clicks, ..
        } = command
        else {
            return false;
        };
        let mut data = self.data.borrow_mut();
        let Some(index) = row_index(&data, *key) else {
            return false;
        };
        let row = data.rows[index];
        // 箭头只翻展开态；行主体一律先选中（选中是行的事实），策略打开时可展开行再翻一次。
        let on_arrow = row.arrow_glyph == Some(*key) || row.arrow == Some(*key);
        if on_arrow {
            if !data.expanded.remove(&row.id) {
                data.expanded.insert(row.id);
            }
            rebuild(cx, self.root, &mut data, true);
            cx.notify_parent(TreeAction::Toggled(row.id));
            return true;
        }
        data.selected = Some(row.id);
        apply_selection(cx, &data);
        cx.notify_parent(TreeAction::Selected {
            id: row.id,
            clicks: *clicks,
        });
        if data.toggle_on_row_click && row.arrow.is_some() {
            if !data.expanded.remove(&row.id) {
                data.expanded.insert(row.id);
            }
            rebuild(cx, self.root, &mut data, true);
            cx.notify_parent(TreeAction::Toggled(row.id));
        }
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

// ---------------------------------------------------------------------------
// 平铺 & 可见行
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct VisibleRow {
    id: u64,
    depth: usize,
    label: Arc<str>,
    has_children: bool,
    expanded: bool,
    glyph: Option<Icon>,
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
            glyph: node.glyph,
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
            glyph: node.glyph,
        });
        flatten_all(&node.children, depth + 1, out);
    }
}
