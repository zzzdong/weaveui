//! `Dom` ↔ 布局引擎的适配器。
//!
//! 三件事：声明样式 → `FlexStyle`；只读实体表构建 `FlexNode` 子树；求解后把
//! 绝对几何与排版载荷写回实体。布局引擎不认识 `scene::Damage`，只报告
//! 「旧 ∪ 新」逻辑矩形，由调用方物理化。

use std::collections::HashSet;
use std::sync::Arc;

use crate::dom::{
    AlignContent, AlignItems, AlignSelf, Display, Dom, Element, FlexDirection as CoreFlexDirection,
    FlexWrap as CoreFlexWrap, JustifyContent, LayoutStyle, NodeData, OverlayEntry, OverlaySpec, Placement,
    PositionType as CorePositionType, PrimitiveState, StyleRef,
};
use crate::geom::{Point, Rect, Size};
use crate::id::NodeId;

use super::flex_node::FlexNode;
use super::measure::{MeasureProvider, MeasureSpec};
use super::style::FlexStyle;
use super::types::{CSSDirection, Direction, DisplayType, FlexAlign, FlexDirection, FlexWrap, PositionType};

fn map_display(display: Display) -> DisplayType {
    match display {
        Display::Flex => DisplayType::Flex,
        Display::Grid => DisplayType::Grid,
        Display::None => DisplayType::None,
    }
}

fn map_direction(direction: CoreFlexDirection) -> FlexDirection {
    match direction {
        CoreFlexDirection::Row => FlexDirection::Row,
        CoreFlexDirection::RowReverse => FlexDirection::RowReverse,
        CoreFlexDirection::Column => FlexDirection::Column,
        CoreFlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
    }
}

fn map_wrap(wrap: CoreFlexWrap) -> FlexWrap {
    match wrap {
        CoreFlexWrap::NoWrap => FlexWrap::NoWrap,
        CoreFlexWrap::Wrap => FlexWrap::Wrap,
        CoreFlexWrap::WrapReverse => FlexWrap::WrapReverse,
    }
}

fn map_position(position: CorePositionType) -> PositionType {
    match position {
        CorePositionType::Relative => PositionType::Relative,
        CorePositionType::Absolute => PositionType::Absolute,
    }
}

fn map_justify(justify: JustifyContent) -> FlexAlign {
    match justify {
        JustifyContent::Start => FlexAlign::Start,
        JustifyContent::End => FlexAlign::End,
        JustifyContent::Center => FlexAlign::Center,
        JustifyContent::SpaceBetween => FlexAlign::SpaceBetween,
        JustifyContent::SpaceAround => FlexAlign::SpaceAround,
        JustifyContent::SpaceEvenly => FlexAlign::SpaceEvenly,
    }
}

fn map_align_items(align: AlignItems) -> FlexAlign {
    match align {
        AlignItems::Auto | AlignItems::Stretch => FlexAlign::Stretch,
        AlignItems::Start => FlexAlign::Start,
        AlignItems::End => FlexAlign::End,
        AlignItems::Center => FlexAlign::Center,
        AlignItems::Baseline => FlexAlign::Baseline,
    }
}

fn map_align_self(align: AlignSelf) -> FlexAlign {
    match align {
        AlignSelf::Auto => FlexAlign::Auto,
        AlignSelf::Start => FlexAlign::Start,
        AlignSelf::End => FlexAlign::End,
        AlignSelf::Center => FlexAlign::Center,
        AlignSelf::Stretch => FlexAlign::Stretch,
        AlignSelf::Baseline => FlexAlign::Baseline,
    }
}

fn map_align_content(align: AlignContent) -> FlexAlign {
    match align {
        AlignContent::Auto | AlignContent::Start => FlexAlign::Start,
        AlignContent::End => FlexAlign::End,
        AlignContent::Center => FlexAlign::Center,
        AlignContent::Stretch => FlexAlign::Stretch,
        AlignContent::SpaceBetween => FlexAlign::SpaceBetween,
        AlignContent::SpaceAround => FlexAlign::SpaceAround,
        AlignContent::Baseline => FlexAlign::Baseline,
    }
}

/// 声明样式 → 引擎样式。`Length::Auto` 经 `resolve()` 变 `NaN`（引擎的 Undefined）。
#[allow(clippy::field_reassign_with_default)]
#[must_use]
pub fn to_flex_style(style: StyleRef<'_>) -> FlexStyle {
    let l = &style.layout;
    let mut f = FlexStyle::default();

    f.display_type = map_display(l.display);
    f.flex_direction = map_direction(l.direction);
    f.flex_wrap = map_wrap(l.wrap);
    f.position_type = map_position(l.position);
    f.justify_content = map_justify(l.justify_content);
    f.align_items = map_align_items(l.align_items);
    f.align_self = map_align_self(l.align_self);
    f.align_content = map_align_content(l.align_content);

    f.flex_grow = l.flex_grow;
    f.flex_shrink = l.flex_shrink;
    f.flex_basis = l.flex_basis.resolve();

    f.dim = [l.width.resolve(), l.height.resolve()];
    f.min_dim = [l.min_width.resolve(), l.min_height.resolve()];
    f.max_dim = [l.max_width.resolve(), l.max_height.resolve()];

    f.item_space = if l.direction.is_row() {
        l.gap.width
    } else {
        l.gap.height
    };
    f.grid_gap = l.gap;
    f.grid_columns = l.grid_columns;
    f.grid_item = l.grid_item;

    apply_edges(&mut f, l);
    f
}

fn apply_edges(f: &mut FlexStyle, l: &LayoutStyle) {
    let rows = [
        (
            CSSDirection::Left,
            l.padding.left,
            l.margin.left,
            l.border.left,
            l.inset.left,
        ),
        (
            CSSDirection::Top,
            l.padding.top,
            l.margin.top,
            l.border.top,
            l.inset.top,
        ),
        (
            CSSDirection::Right,
            l.padding.right,
            l.margin.right,
            l.border.right,
            l.inset.right,
        ),
        (
            CSSDirection::Bottom,
            l.padding.bottom,
            l.margin.bottom,
            l.border.bottom,
            l.inset.bottom,
        ),
    ];
    for (dir, padding, margin, border, inset) in rows {
        f.set_padding(dir, padding);
        f.set_margin(dir, margin);
        f.set_border(dir, border);
        f.set_position(dir, inset);
    }
}

/// 只读实体表构建 `FlexNode` 子树（每帧重建，值语义）。
#[must_use]
pub fn build_node(store: &Dom, id: Element) -> FlexNode {
    let Some(node) = store.get(id) else {
        return FlexNode::new(id.node().to_bits(), FlexStyle::default());
    };
    let mut flex = FlexNode::new(id.node().to_bits(), to_flex_style(node.style()));

    if let NodeData::Text { content, font } = &node.data {
        // 测量只产几何：颜色由 scene 在绘制边界注入排版结果（阶段 8c）。
        let mut spec = MeasureSpec::text(id.node().to_bits(), Arc::clone(content), font.clone());
        spec.wrap = true;
        spec.max_width = None;
        flex.measure = Some(spec);
    }
    match &node.data {
        // 没有显式宽高时按位图尺寸测量；显式尺寸由 flex 样式覆盖。
        NodeData::Image { data, .. } => flex.intrinsic_size = Some((data.width as f64, data.height as f64)),
        NodeData::Icon { size, .. } => flex.intrinsic_size = Some((*size, *size)),
        NodeData::Scroll { .. } => flex.style.overflow_scroll = true,
        _ => {}
    }

    for child in store.children(id) {
        flex.add_child(build_node(store, *child));
    }
    if matches!(node.data, NodeData::Scroll { .. }) {
        for child in &mut flex.children {
            child.style.flex_grow = 0.0;
            child.style.flex_shrink = 0.0;
        }
    }
    flex
}

/// 重排一组实体，返回需要重画的逻辑矩形。
///
/// 普通实体在已求解时沿用自身尺寸（父给的可用空间没变），只有尚未求解的才用
/// `available`。**主树根例外**：它没有父容器，可用空间就是视口，所以总是按
/// `available` 求解——窗口 resize 后由调用方把根标脏，几何随之跟随新视口。
///
/// **浮层根是独立根**，不按 `layout.origin` 续写：本次求解直接以
/// [`OverlaySpec::origin`] 给出的绝对原点写回，因此不存在"先放原点再平移"的中间态。
/// 主树先写回，锚点用的就是本帧的新几何；锚点移动 / 窗口 resize 会让目标原点变化，
/// 下一帧自动重解。子树没脏且目标原点没变时完全跳过，静止帧不做任何布局求解。
pub fn relayout(store: &mut Dom, ids: &[Element], available: Size, measures: &dyn MeasureProvider) -> Vec<Rect> {
    let mut regions = Vec::new();
    let overlays = store.overlays().to_vec();
    // 脏集合收敛成**布局边界**：父也在集合里的节点由父的子树一次算干净。
    // 没有这一步时，首帧（所有实体都是新建）会把每个内部节点都当成独立根，
    // 用视口尺寸求解并覆盖父刚写回的几何——宽高为 0 的弹性子节点（如进度条
    // 剩余段）会因此变成整窗大小。
    let pending: HashSet<Element> = ids.iter().copied().collect();

    // 主树：浮层子树里的脏 id 全部跳过，由下面的浮层根统一求解一次。
    for id in ids {
        if !store.contains(*id) || overlays.iter().any(|entry| store.belongs_to(*id, entry.root)) {
            continue;
        }
        if let Some(parent) = store.parent_of(*id)
            && pending.contains(&parent)
            && !overlays.iter().any(|entry| entry.root == parent)
        {
            continue;
        }
        let (base, (width, height)) = {
            let layout = store.get(*id).expect("实体存在").layout;
            let size = if *id == store.root() || !layout.size_is_stable() {
                (available.width, available.height)
            } else {
                (layout.size.width, layout.size.height)
            };
            (layout.origin, size)
        };
        let mut flex = build_node(store, *id);
        if *id == store.root() {
            // 顶层 Widget 根声明「填满视口」时，把可用空间写成**确定尺寸**。
            // 它们挂在 DOM 根下：交叉轴（宽度）默认 stretch 已经填满，但主轴（高度）
            // 是内容尺寸——窗口拉高不会跟着长，内部的滚动容器也就拿不到固定高度。
            let fill: Vec<u64> = store
                .children(*id)
                .iter()
                .filter(|child| store.get(**child).is_some_and(|node| node.style().layout.fill_viewport))
                .map(|child| child.node().to_bits())
                .collect();
            for child in &mut flex.children {
                if fill.contains(&child.id) {
                    child.style.dim = [available.width, available.height];
                }
            }
        }
        flex.layout(width, height, Direction::Ltr, measures);
        let offset = Point::new(base.x - flex.get_left(), base.y - flex.get_top());
        write_back(store, &flex, offset, &mut regions);
    }

    for (index, entry) in overlays.iter().enumerate() {
        if !store.contains(entry.root) {
            continue;
        }
        let dirty = ids.iter().any(|id| store.belongs_to(*id, entry.root));
        let stack_y = top_center_stack_y(store, &overlays, index);
        if !dirty && target_unchanged(store, entry, available, stack_y) {
            continue;
        }
        layout_overlay_root(store, entry, available, measures, &mut regions, stack_y);
    }
    regions
}

/// 同屏多条顶部居中消息按声明顺序纵向堆叠：偏移取前面各条的实际高度 + 间隙。
const TOP_CENTER_GAP: f64 = 8.0;

fn top_center_stack_y(store: &Dom, overlays: &[OverlayEntry], index: usize) -> f64 {
    if !matches!(overlays[index].spec.placement, Placement::TopCenter { .. }) {
        return 0.0;
    }
    overlays[..index]
        .iter()
        .filter(|previous| matches!(previous.spec.placement, Placement::TopCenter { .. }))
        .filter_map(|previous| store.get(previous.root))
        .map(|node| node.layout.size.height + TOP_CENTER_GAP)
        .sum()
}

/// 锚点在主树里的当前包围盒（布局已写回，滚动后的坐标也包含在内）。
fn anchor_rect(store: &Dom, spec: &OverlaySpec) -> Option<Rect> {
    match spec.placement {
        Placement::Anchored { anchor, .. } => store.get(anchor).map(|node| node.damage_rect()),
        _ => None,
    }
}

fn target_unchanged(store: &Dom, entry: &OverlayEntry, available: Size, stack_y: f64) -> bool {
    let Some(node) = store.get(entry.root) else {
        return false;
    };
    let target = entry
        .spec
        .origin(available, node.layout.size, anchor_rect(store, &entry.spec), stack_y);
    nearly_equal(target, node.layout.origin)
}

fn nearly_equal(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01
}

/// 以目标原点求解并写回一棵浮层子树：尺寸来自本次 flex 求解，原点来自声明，
/// 二者在同一次 `write_back` 里落到实体表。
fn layout_overlay_root(
    store: &mut Dom,
    entry: &OverlayEntry,
    available: Size,
    measures: &dyn MeasureProvider,
    out: &mut Vec<Rect>,
    stack_y: f64,
) {
    let (width, height) = if entry.spec.fit_content {
        // Auto 求解：文本按内容测量、容器取 Children 内容尺寸；不能用视口宽，
        // 否则根节点被撑满窗口（"跟随内容"就无从谈起）。
        (f64::NAN, f64::NAN)
    } else {
        let layout = store.get(entry.root).expect("浮层根存在").layout;
        if layout.size_is_stable() {
            (layout.size.width, layout.size.height)
        } else {
            (available.width, available.height)
        }
    };
    let mut flex = build_node(store, entry.root);
    flex.layout(width, height, Direction::Ltr, measures);
    let size = Size::new(flex.get_width(), flex.get_height());
    let target = entry
        .spec
        .origin(available, size, anchor_rect(store, &entry.spec), stack_y);
    let offset = Point::new(target.x - flex.get_left(), target.y - flex.get_top());
    write_back(store, &flex, offset, out);
}

/// 写回一棵求解结果，返回该子树的布局包围盒（供父级累加成 `Layout::subtree`）。
fn write_back(store: &mut Dom, flex: &FlexNode, offset: Point, out: &mut Vec<Rect>) -> Rect {
    // 隐藏子树不参与求解；写回假几何会覆盖它上次可见时的位置，让锚定与命中读到错值。
    if flex.style.display_type == DisplayType::None {
        return Rect::ZERO;
    }
    let id = Element::from(NodeId::from_bits(flex.id));
    let abs = Point::new(offset.x + flex.get_left(), offset.y + flex.get_top());
    let size = Size::new(flex.get_width(), flex.get_height());
    let new = Rect::from_origin_size(abs, size);
    let old_damage = store.get(id).map_or(new, crate::dom::Node::damage_rect);

    let Some(scroll_shift) = write_node(store, id, flex, abs, size, new) else {
        return Rect::ZERO;
    };

    // 登记绘制外扩（阴影 / 聚焦环 / 把手）的旧 ∪ 新，而不只是裸布局盒。
    let new_damage = store.get(id).map_or(new, crate::dom::Node::damage_rect);
    if old_damage != new_damage {
        out.push(old_damage.union(new_damage));
    }
    let child_offset = Point::new(abs.x + scroll_shift.x, abs.y + scroll_shift.y);
    let mut subtree = new;
    for child in &flex.children {
        subtree = subtree.union(write_back(store, child, child_offset, out));
    }

    // 内容尺寸取直接子节点右下角（内容坐标），供滚动范围与滚动条计算。
    let mut content = size;
    for child in &flex.children {
        content.width = content.width.max(child.get_left() + child.get_width());
        content.height = content.height.max(child.get_top() + child.get_height());
    }
    // 子树包围盒自底向上累加：命中靠它剪枝，漏算会让指针事件落到错误的节点上。
    if let Some(node) = store.node_mut(id) {
        node.layout.content_size = content;
        node.layout.subtree = subtree;
    }
    subtree
}

/// 写一个节点的几何、排版载荷与滚动偏移；返回滚动平移量。
///
/// 一次 `node_mut` 完成全部读写：槽位查找在每帧布局里是 O(节点数) 的热路径，
/// 拆成多次 `get` / `node_mut` 会让它凭空多出几倍开销。
///
/// 滚动偏移只在这里应用：布局仍按内容坐标求解，写回时才把子树整体平移。
/// 绘制、命中、损伤因此共用同一份坐标，不会出现"画的位置和点的位置不同"。
fn write_node(store: &mut Dom, id: Element, flex: &FlexNode, abs: Point, size: Size, new: Rect) -> Option<Point> {
    let node = store.node_mut(id)?;

    let scroll_shift = match (&node.data, &node.state.primitive) {
        (NodeData::Scroll { axis, .. }, PrimitiveState::ScrollView(scroll)) => match axis {
            crate::dom::ScrollAxis::Vertical => Point::new(0.0, -scroll.offset),
            crate::dom::ScrollAxis::Horizontal => Point::new(-scroll.offset, 0.0),
        },
        _ => Point::ZERO,
    };

    node.layout.origin = abs;
    node.layout.size = size;

    if let PrimitiveState::Text(text) = &mut node.state.primitive {
        if flex.measure_payload.is_some() {
            text.shape = flex.measure_payload.clone();
        }
        text.wrap_width = flex.measured_wrap_width;
    }
    let multiline = matches!(&node.data, NodeData::TextInput { multiline: true, .. });
    if let PrimitiveState::TextInput(input) = &mut node.state.primitive {
        input
            .editor
            .set_wrap_width(multiline.then(|| node.layout_style.content_size(new).width));
    }
    Some(scroll_shift)
}
