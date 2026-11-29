//! DOM 节点表：跨帧保留的节点集合，是结构 / 样式 / 状态 / 几何的唯一真源。
//!
//! 写面分三类，全部经本类型的方法：
//! - 结构：`create_detached` / `attach` / `remove_subtree`；
//! - 属性：`set_data` / `set_layout` / `set_visual` / `set_text` / `set_value` / `set_slider` / `set_tooltip`；
//! - 几何：布局引擎直接写 `Node.layout`（热路径避免多次槽位查找）；`set_layout`
//!   保留给需要整体替换的测试与工具。
//!
//! 每次写入都把影响记进 [`Dom::pending`]（`Invalidations`），帧末由 Runtime 取走。
//! 「谁写状态谁报告失效」在这里是结构性的：没有绕开它写 `Node` 字段的公开路径。

use std::sync::Arc;

use slotmap::SlotMap;

use crate::geom::Rect;

use super::data::NodeData;
use super::handle::Element;
use super::invalidate;
use super::layout::Layout;
use super::overlay::OverlayEntry;
use super::state::{PrimitiveState, State};
use super::style::{LayoutStyle, Style, StyleRef, VisualStyle};
use crate::id::{NodeId, WidgetId};

/// 一个 DOM 节点：数据 + 样式 + 原语状态 + 布局几何 + 树关系 + 归属。
///
/// 身份就是 [`Element`]（slotmap 句柄，带代际），所以这里不再另存 key。
pub struct Node {
    /// 节点数据（原语载荷）。
    pub(crate) data: NodeData,
    /// 布局属性：只走重排通道。
    pub(crate) layout_style: LayoutStyle,
    /// 视觉属性：只走重绘通道。
    pub(crate) visual: VisualStyle,
    /// 运行时状态（只有原语行为写）。
    pub(crate) state: State,
    /// 布局回写的几何（也是包围盒的唯一来源）。
    pub(crate) layout: Layout,
    /// 父节点。
    pub(crate) parent: Option<Element>,
    /// 子节点，顺序即绘制序。
    pub(crate) children: Vec<Element>,
    /// 悬停提示文案。
    pub(crate) tooltip: Option<Arc<str>>,
    /// 该节点归属的 Widget 实例（`Ctx` 创建时自动填写，写入时校验）。
    pub(crate) owner: Option<WidgetId>,
}

impl Node {
    /// 节点数据。
    #[must_use]
    pub fn data(&self) -> &NodeData {
        &self.data
    }

    /// 组合只读视图（布局属性 + 视觉属性）。
    ///
    /// 写入不经过这里：`Dom::set_layout` / `Dom::set_visual` 是两条独立通道。
    #[must_use]
    pub fn style(&self) -> StyleRef<'_> {
        StyleRef {
            layout: &self.layout_style,
            visual: &self.visual,
        }
    }

    /// 布局属性。
    #[must_use]
    pub fn layout_style(&self) -> &LayoutStyle {
        &self.layout_style
    }

    /// 视觉属性。
    #[must_use]
    pub fn visual(&self) -> &VisualStyle {
        &self.visual
    }

    /// 原语状态。
    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// 布局几何。
    #[must_use]
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 父节点。
    #[must_use]
    pub fn parent(&self) -> Option<Element> {
        self.parent
    }

    /// 子节点（顺序即绘制序）。
    #[must_use]
    pub fn child_nodes(&self) -> &[Element] {
        &self.children
    }

    /// 悬停提示文案。
    #[must_use]
    pub fn tooltip(&self) -> Option<&Arc<str>> {
        self.tooltip.as_ref()
    }

    /// 归属的 Widget 实例。
    #[must_use]
    pub fn owner(&self) -> Option<WidgetId> {
        self.owner
    }

    /// 当前可用来登记损伤的矩形：布局盒 + 数据特有的绘制外扩（滑块把手 / 阴影等）。
    #[must_use]
    pub fn damage_rect(&self) -> Rect {
        self.data.paint_bounds(self.style(), self.layout.bounds())
    }
}

/// 一次帧内累积的失效。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Invalidations {
    /// 需要重排的节点（由 `layout::dirty::lift` 收敛成边界）。
    pub layout: Vec<Element>,
    /// 需要重画的逻辑矩形并集。
    pub damage: Option<Rect>,
    /// 是否有节点发生了视觉变化（几何为 0 时 `damage` 为空，但仍要报告这一事实）。
    pub visual: bool,
    /// 结构（增删 / 重排）是否变化。
    pub structural: bool,
    /// 遮罩栈是否变化（整窗重画 + 焦点重定域）。
    pub mask_changed: bool,
}

impl Invalidations {
    /// 并进一个损伤矩形（空矩形忽略）。
    pub fn add_damage(&mut self, rect: Rect) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        self.damage = Some(self.damage.map_or(rect, |existing| existing.union(rect)));
    }

    /// 取走并清空内容。
    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }
}

/// 一次子树删除的结果。
///
/// `owners` 是「删除事实」的一部分：结构被删掉时，挂在上面的 Widget 实例必须由
/// 持有实例表的一方清理。`dom` 不认识实例表，所以只报告归属，不代替它做决定。
#[derive(Debug, Default)]
pub struct Removed {
    /// 被删节点（先序）。
    pub nodes: Vec<Element>,
    /// 这些节点归属的 Widget 实例（去重）。
    pub owners: Vec<WidgetId>,
}

/// DOM 节点表。主树根节点固定为一个 `Div`（不可删除）；浮层是额外的独立根。
pub struct Dom {
    nodes: SlotMap<NodeId, Node>,
    root: Element,
    /// 浮层栈：数组顺序即 Layer 顺序（后声明的在上，命中逆序遍历）。
    overlays: Vec<OverlayEntry>,
    /// 本帧累积的失效。
    pending: Invalidations,
}

impl Dom {
    /// 建一棵只有根节点的 DOM。
    #[must_use]
    pub fn new() -> Self {
        let mut nodes: SlotMap<NodeId, Node> = SlotMap::with_key();
        let root = Element::from(nodes.insert(Node {
            data: NodeData::Div,
            layout_style: LayoutStyle::default(),
            visual: VisualStyle::default(),
            state: State::for_data(&NodeData::Div, &Style::default()),
            layout: Layout::default(),
            parent: None,
            children: Vec::new(),
            owner: None,
            tooltip: None,
        }));
        Self {
            nodes,
            root,
            overlays: Vec::new(),
            pending: Invalidations::default(),
        }
    }

    /// 主树根节点。
    #[must_use]
    pub fn root(&self) -> Element {
        self.root
    }

    /// 浮层栈（底 → 顶）。
    #[must_use]
    pub fn overlays(&self) -> &[OverlayEntry] {
        &self.overlays
    }

    /// 最上层的模态浮层根（Tab 焦点范围与键盘隔离的边界）。
    #[must_use]
    pub fn top_modal_root(&self) -> Option<Element> {
        self.overlays
            .iter()
            .rev()
            .find(|entry| entry.spec.is_modal())
            .map(|entry| entry.root)
    }

    /// `id` 是否在 `root` 的子树里（含 `root` 自身）。
    #[must_use]
    pub fn belongs_to(&self, id: Element, root: Element) -> bool {
        let mut current = Some(id);
        while let Some(node) = current {
            if node == root {
                return true;
            }
            current = self.parent_of(node);
        }
        false
    }

    /// 节点总数（含根）。
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// 除根之外是否没有节点。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    /// 节点是否存在。
    #[must_use]
    pub fn contains(&self, id: Element) -> bool {
        self.nodes.contains_key(id.node())
    }

    /// 只读访问。
    #[must_use]
    pub fn get(&self, id: Element) -> Option<&Node> {
        self.nodes.get(id.node())
    }

    /// 父节点。
    #[must_use]
    pub fn parent_of(&self, id: Element) -> Option<Element> {
        self.nodes.get(id.node()).and_then(|node| node.parent)
    }

    /// 子节点切片（顺序即绘制序）。
    #[must_use]
    pub fn children(&self, id: Element) -> &[Element] {
        self.nodes.get(id.node()).map_or(&[], |node| node.children.as_slice())
    }

    /// 读节点的 Widget 归属（命中归属、关闭请求落点都读这里）。
    #[must_use]
    pub fn owner_of(&self, id: Element) -> Option<WidgetId> {
        self.nodes.get(id.node()).and_then(|node| node.owner)
    }

    /// 开一层浮层：独立根 + 栈序入表。
    pub fn push_overlay(&mut self, entry: OverlayEntry) {
        self.pending.structural = true;
        self.pending.visual = true;
        self.pending.mask_changed |= entry.spec.mask.is_some();
        self.pending.layout.push(entry.root);
        self.overlays.push(entry);
    }

    /// 关一层浮层：从栈里摘掉并删除它的 DOM 子树（旧像素并入损伤）。
    ///
    /// 返回被删子树，调用方据此清理挂在上面的 Widget 实例；`None` 表示没有这一层。
    pub fn close_overlay(&mut self, root: Element) -> Option<Removed> {
        let index = self.overlays.iter().position(|entry| entry.root == root)?;
        let entry = self.overlays.remove(index);
        self.pending.mask_changed |= entry.spec.mask.is_some();
        self.pending.structural = true;
        Some(self.remove_subtree(root))
    }

    /// 取走本帧累积的失效（帧末由 Runtime 调用）。
    #[must_use]
    pub fn take_invalidations(&mut self) -> Invalidations {
        self.pending.take()
    }

    /// 本帧是否有未取走的失效（测试与调试用）。
    #[must_use]
    pub fn has_pending(&self) -> bool {
        self.pending.damage.is_some()
            || self.pending.visual
            || !self.pending.layout.is_empty()
            || self.pending.structural
            || self.pending.mask_changed
    }

    // ---- 结构写入 ----

    /// 建一个**未挂载**的节点，归属给定 Widget。
    pub fn create_detached(&mut self, owner: WidgetId, data: NodeData, style: Style) -> Element {
        let state = State::for_data(&data, &style);
        Element::from(self.nodes.insert(Node {
            data,
            layout_style: style.layout,
            visual: style.visual,
            state,
            layout: Layout::default(),
            parent: None,
            children: Vec::new(),
            owner: Some(owner),
            tooltip: None,
        }))
    }

    /// 把节点挂到父节点末尾（等价 `insert_before(parent, child, None)`）。
    pub fn attach(&mut self, parent: Element, child: Element) {
        self.insert_before(parent, child, None);
    }

    /// 把节点放到父节点里 `before` 之前（`None` = 末尾）。
    ///
    /// 三种用途共用一条路径：**插入**（未挂载的节点）、**移动**（已挂在任意父节点下，
    /// 先摘再插，不会重复出现在 `children` 里）、**排序**（列表按 key 复用行）。
    /// `before` 不是当前直接子节点时退化为末尾追加（重排的收尾步依赖这一点）。
    pub fn insert_before(&mut self, parent: Element, child: Element, before: Option<Element>) {
        if parent == child || !self.nodes.contains_key(parent.node()) || !self.nodes.contains_key(child.node()) {
            return;
        }
        // 先摘：移动时旧位置必须消失，否则同一个节点会在 children 里出现两次。
        let old_parent = self.nodes.get(child.node()).and_then(|node| node.parent);
        if let Some(old) = old_parent
            && let Some(node) = self.nodes.get_mut(old.node())
        {
            node.children.retain(|existing| *existing != child);
        }
        let index = before.and_then(|before| {
            self.nodes
                .get(parent.node())
                .and_then(|node| node.children.iter().position(|existing| *existing == before))
        });
        if let Some(node) = self.nodes.get_mut(parent.node()) {
            match index {
                Some(index) => node.children.insert(index, child),
                None => node.children.push(child),
            }
        }
        if let Some(node) = self.nodes.get_mut(child.node()) {
            node.parent = Some(parent);
        }
        self.pending.structural = true;
        self.pending.layout.push(parent);
        self.pending.layout.push(child);
        if let Some(old) = old_parent.filter(|old| *old != parent) {
            self.pending.layout.push(old);
        }
    }

    /// 删除子树，返回被删节点（先序）与它们的归属实例。主树根不可删除，悬空 id 是 no-op。
    pub fn remove_subtree(&mut self, id: Element) -> Removed {
        if id == self.root || !self.nodes.contains_key(id.node()) {
            return Removed::default();
        }
        let parent = self.parent_of(id);
        let mut nodes = Vec::new();
        let mut owners: Vec<WidgetId> = Vec::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let Some(node) = self.nodes.get(current.node()) {
                // 先记旧像素，节点删掉后就无从得知了。
                self.pending.visual = true;
                self.pending.add_damage(node.damage_rect());
                if let Some(owner) = node.owner
                    && !owners.contains(&owner)
                {
                    owners.push(owner);
                }
                stack.extend(node.children.iter().copied());
            }
            nodes.push(current);
        }
        if let Some(parent) = parent
            && let Some(node) = self.nodes.get_mut(parent.node())
        {
            node.children.retain(|child| *child != id);
            self.pending.layout.push(parent);
        }
        for removed_id in &nodes {
            self.nodes.remove(removed_id.node());
        }
        self.pending.structural = true;
        Removed { nodes, owners }
    }

    /// 写入悬停提示文案（不影响像素：气泡由 Runtime 自己绘制）。
    pub fn set_tooltip(&mut self, id: Element, text: Option<Arc<str>>) {
        if let Some(node) = self.nodes.get_mut(id.node()) {
            node.tooltip = text;
        }
    }

    // ---- 属性写入（唯一失效入口）----

    /// 只写数据。原语种类变化必须走「删旧建新」，这里只处理同 kind 的更新。
    pub fn set_data(&mut self, id: Element, data: NodeData) {
        let Some(node) = self.nodes.get_mut(id.node()) else {
            return;
        };
        debug_assert_eq!(node.data.kind(), data.kind(), "种类变化必须换节点");
        let change = invalidate::between(&node.data, node.style(), &data, node.style());
        if !change.is_empty() {
            self.pending.add_damage(node.damage_rect());
        }
        if change.visual {
            self.pending.visual = true;
        }
        if change.layout {
            self.pending.layout.push(id);
        }
        if change.shape
            && let PrimitiveState::Text(text) = &mut node.state.primitive
        {
            text.invalidate_shape();
        }
        node.data = data;
        // 滑块量程是声明、当前值是状态：量程变了必须把状态夹回新范围，
        // 否则把手会画在轨道外，命中与绘制也会对不上。
        let (range, value) = match (&node.data, &node.state.primitive) {
            (NodeData::Slider(spec), PrimitiveState::Slider(state)) => (spec.range(), state.value),
            _ => return,
        };
        let clamped = if value.is_finite() {
            value.clamp(range.0, range.1)
        } else {
            range.0
        };
        if clamped != value {
            if let PrimitiveState::Slider(state) = &mut node.state.primitive {
                state.value = clamped;
            }
            self.pending.visual = true;
        }
    }

    /// 只写布局属性：只产生重排通道的失效。
    ///
    /// 旧包围盒在写入前登记；新包围盒由布局写回时补（`old ∪ new`）。
    pub fn set_layout(&mut self, id: Element, layout: LayoutStyle) {
        let Some(node) = self.nodes.get_mut(id.node()) else {
            return;
        };
        if node.layout_style == layout {
            return;
        }
        let damage = node.damage_rect();
        node.layout_style = layout;
        self.pending.visual = true;
        self.pending.layout.push(id);
        self.pending.add_damage(damage);
    }

    /// 只写视觉属性：只产生重绘通道的失效。
    pub fn set_visual(&mut self, id: Element, visual: VisualStyle) {
        let Some(node) = self.nodes.get_mut(id.node()) else {
            return;
        };
        if node.visual == visual {
            return;
        }
        let damage = node.damage_rect();
        node.visual = visual;
        self.pending.visual = true;
        self.pending.add_damage(damage);
    }

    /// 写文本内容（非文本节点是 no-op）。
    pub fn set_text(&mut self, id: Element, text: impl Into<Arc<str>>) {
        let text = text.into();
        let Some(mut data) = self.nodes.get(id.node()).map(|node| node.data.clone()) else {
            return;
        };
        if let NodeData::Text { content, .. } = &mut data {
            if *content == text {
                return;
            }
            *content = text;
            self.set_data(id, data);
        }
    }

    /// 程序化写输入框文本（编辑真值仍是原语状态，见 `InputState`）。
    pub fn set_value(&mut self, id: Element, value: &str) {
        let Some(node) = self.nodes.get_mut(id.node()) else {
            return;
        };
        let damage = node.damage_rect();
        {
            let PrimitiveState::TextInput(input) = &mut node.state.primitive else {
                return;
            };
            if input.value() == value {
                return;
            }
            input.editor.set_text(value);
        }
        self.pending.visual = true;
        self.pending.layout.push(id);
        self.pending.add_damage(damage);
    }

    /// 程序化写滑块值（拖动时由原语行为直接写 `SliderState`，这里给控件用）。
    pub fn set_slider(&mut self, id: Element, value: f64) {
        let Some(node) = self.nodes.get_mut(id.node()) else {
            return;
        };
        let damage = node.damage_rect();
        let (min, max) = match &node.data {
            NodeData::Slider(spec) => spec.range(),
            _ => return,
        };
        let clamped = if value.is_finite() { value.clamp(min, max) } else { min };
        {
            let PrimitiveState::Slider(state) = &mut node.state.primitive else {
                return;
            };
            if state.value == clamped {
                return;
            }
            state.value = clamped;
        }
        self.pending.visual = true;
        self.pending.add_damage(damage);
    }

    // ---- 几何写入（只有布局引擎）----

    /// 整体替换几何（**仅测试**）。布局引擎的热路径直接写 `Node.layout`
    /// （一次 `node_mut` 完成读写），生产代码不经过这里。
    #[cfg(test)]
    pub(crate) fn set_geometry(&mut self, id: Element, layout: Layout) {
        if let Some(node) = self.nodes.get_mut(id.node()) {
            node.layout = layout;
        }
    }

    /// 受控可变访问（仅 crate 内，供原语行为使用）。
    pub(crate) fn node_mut(&mut self, id: Element) -> Option<&mut Node> {
        self.nodes.get_mut(id.node())
    }
}

impl Default for Dom {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{Length, PositionType};

    fn child(dom: &mut Dom, parent: Element, data: NodeData) -> Element {
        let id = dom.create_detached(WidgetId::default(), data, Style::default());
        dom.attach(parent, id);
        id
    }

    #[test]
    fn new_dom_has_only_a_root_and_no_pending() {
        let dom = Dom::new();
        assert_eq!(dom.len(), 1);
        assert!(dom.is_empty());
        assert!(!dom.has_pending());
        assert!(dom.children(dom.root()).is_empty());
    }

    #[test]
    fn attach_links_both_ends_and_marks_structure() {
        let mut dom = Dom::new();
        let root = dom.root();
        let child = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        dom.attach(root, child);
        assert_eq!(dom.children(root), &[child]);
        assert_eq!(dom.parent_of(child), Some(root));
        let inv = dom.take_invalidations();
        assert!(inv.structural);
        assert!(inv.layout.contains(&root));
        assert!(!dom.has_pending());
    }

    #[test]
    fn insert_before_appends_moves_and_never_duplicates() {
        let mut dom = Dom::new();
        let root = dom.root();
        let first = child(&mut dom, root, NodeData::Div);
        let second = child(&mut dom, root, NodeData::Div);
        let third = child(&mut dom, root, NodeData::Div);
        assert_eq!(dom.children(root), &[first, second, third]);

        // 插到中间
        let inserted = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        dom.insert_before(root, inserted, Some(second));
        assert_eq!(dom.children(root), &[first, inserted, second, third]);

        // 移动已挂载节点：旧位置消失，不重复
        dom.insert_before(root, third, Some(first));
        assert_eq!(dom.children(root), &[third, first, inserted, second]);

        // None = 末尾
        dom.insert_before(root, third, None);
        assert_eq!(dom.children(root), &[first, inserted, second, third]);
        assert_eq!(dom.children(root).iter().filter(|id| **id == third).count(), 1);

        // 换父节点
        let other = child(&mut dom, root, NodeData::Div);
        dom.insert_before(other, first, None);
        assert_eq!(dom.parent_of(first), Some(other));
        assert!(!dom.children(root).contains(&first));
    }

    #[test]
    fn removing_subtree_cleans_parent_and_ids() {
        let mut dom = Dom::new();
        let root = dom.root();
        let parent = child(&mut dom, root, NodeData::Div);
        let grandchild = child(
            &mut dom,
            parent,
            NodeData::Text {
                content: "hi".into(),
                font: crate::dom::FontSpec::default(),
            },
        );
        assert_eq!(dom.children(parent), &[grandchild]);

        let removed = dom.remove_subtree(parent);
        assert_eq!(removed.nodes.len(), 2, "子树整体删除");
        assert_eq!(removed.owners.len(), 1, "归属随删除一起上报");
        assert!(dom.get(parent).is_none());
        assert!(dom.get(grandchild).is_none());
        assert!(dom.children(dom.root()).is_empty());
        let inv = dom.take_invalidations();
        assert!(inv.visual && inv.structural, "删除要报告结构 + 视觉变化");
    }

    #[test]
    fn root_cannot_be_removed() {
        let mut dom = Dom::new();
        let root = dom.root();
        assert!(dom.remove_subtree(root).nodes.is_empty());
        assert!(dom.get(root).is_some());
    }

    #[test]
    fn set_layout_marks_layout_for_a_width_change() {
        let mut dom = Dom::new();
        let root = dom.root();
        let id = child(&mut dom, root, NodeData::Div);
        let layout = Layout {
            size: crate::geom::Size::new(40.0, 20.0),
            ..Layout::default()
        };
        dom.set_geometry(id, layout);
        let _ = dom.take_invalidations();

        let wide = LayoutStyle {
            width: Length::px(80.0),
            ..LayoutStyle::default()
        };
        dom.set_layout(id, wide);

        let inv = dom.take_invalidations();
        assert_eq!(inv.layout, vec![id]);
        assert!(inv.damage.is_some());
    }

    #[test]
    fn empty_damage_is_reported_as_visual_only() {
        let mut dom = Dom::new();
        let root = dom.root();
        let id = child(&mut dom, root, NodeData::Div);
        let _ = dom.take_invalidations();

        let visual = VisualStyle {
            background: crate::geom::Color::BLACK,
            ..VisualStyle::default()
        };
        dom.set_visual(id, visual);

        let inv = dom.take_invalidations();
        assert!(inv.visual, "几何为 0 也要报告视觉变化");
        assert!(inv.damage.is_none(), "空矩形不进损伤");
    }

    #[test]
    fn tooltip_is_not_a_paint_change() {
        let mut dom = Dom::new();
        let root = dom.root();
        let id = child(&mut dom, root, NodeData::Div);
        let _ = dom.take_invalidations();
        dom.set_tooltip(id, Some("hi".into()));
        assert!(!dom.has_pending());
        assert_eq!(
            dom.get(id).unwrap().tooltip().map(|t| t.to_string()),
            Some("hi".to_string())
        );
    }

    #[test]
    fn set_value_updates_the_input_and_invalidates() {
        let mut dom = Dom::new();
        let root = dom.root();
        let id = child(
            &mut dom,
            root,
            NodeData::TextInput {
                initial: "a".into(),
                placeholder: "".into(),
                font: crate::dom::FontSpec::default(),
                multiline: false,
                secure: false,
                passive: false,
                ime: true,
                placeholder_color: None,
                selection_color: None,
            },
        );
        let size = Layout {
            size: crate::geom::Size::new(60.0, 24.0),
            ..Layout::default()
        };
        dom.set_geometry(id, size);
        let _ = dom.take_invalidations();
        dom.set_value(id, "abc");
        let inv = dom.take_invalidations();
        assert!(inv.visual);
        assert_eq!(inv.layout, vec![id]);
        assert!(inv.damage.is_some());
    }

    #[test]
    fn set_slider_clamps_to_range() {
        let mut dom = Dom::new();
        let root = dom.root();
        let id = child(
            &mut dom,
            root,
            NodeData::Slider(crate::dom::SliderSpec {
                min: 0.0,
                max: 10.0,
                value: 3.0,
                thumb_size: 10.0,
                fill_color: crate::geom::Color::BLACK,
                thumb_color: crate::geom::Color::WHITE,
                thumb_border_width: 1.0,
            }),
        );
        let _ = dom.take_invalidations();
        dom.set_slider(id, 99.0);
        assert!(dom.take_invalidations().visual);
        let value = match &dom.get(id).unwrap().state().primitive {
            PrimitiveState::Slider(state) => state.value,
            _ => panic!("必须是滑块"),
        };
        assert_eq!(value, 10.0);
    }

    #[test]
    fn overlay_stack_tracks_order_and_modal_root() {
        let mut dom = Dom::new();
        let content = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        dom.push_overlay(OverlayEntry {
            spec: crate::dom::OverlaySpec::centered().mask(crate::geom::Color::BLACK),
            root: content,
        });
        assert_eq!(dom.overlays().len(), 1);
        assert_eq!(dom.top_modal_root(), Some(content));
        assert!(dom.take_invalidations().mask_changed);

        dom.close_overlay(content);
        assert!(dom.overlays().is_empty());
        assert!(!dom.contains(content));
    }

    #[test]
    fn absolute_position_is_a_layout_field() {
        let mut style = Style::default();
        style.layout.position = PositionType::Absolute;
        assert_eq!(style.layout.position, PositionType::Absolute);
    }
}
