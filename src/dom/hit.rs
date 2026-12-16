//! 无状态命中测试：只读实体表，产出事件落点。
//!
//! 判据与绘制序同源：浮层在独立 Layer 里，命中按栈序**逆序**优先于主树；
//! 树内同级按 `z_index` 稳定升序绘制，命中按 z 分组降序逐层回退；子节点优先于父节点；
//! 文本叶子穿透；滚动容器把子节点裁到视口内；`PointerEvents::None` 让整棵子树不可命中。
//!
//! 有遮罩的浮层同时是命中屏障：点在浮层内容之外时不会落到下层（模态）。

use crate::geom::{Affine, Point, is_identity};

use super::{Dom, Element, Kind, PointerEvents};

/// 整窗命中结果：身份一律用浮层的稳定声明 `Element`，不传数组下标
/// （下标会随栈序 / 复用变化而失效，下游还得回头反推语义）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SceneHit {
    /// 命中的实体（遮罩拦住时为空）。
    pub node: Option<Element>,
    /// 命中的遮罩所属浮层。
    pub mask: Option<Element>,
    /// 命中内容所在的浮层（主树为 `None`）。
    pub layer: Option<Element>,
    /// 命中时刻的栈顶浮层（`None` 表示没有浮层）。
    pub top: Option<Element>,
}

/// 整窗命中：浮层栈自顶向下，模态浮层的遮罩截断下层，最后才是主树。
#[must_use]
pub fn hit_scene(store: &Dom, point: Point) -> SceneHit {
    let top = store.overlays().last().map(|entry| entry.root);
    for entry in store.overlays().iter().rev() {
        if let Some(id) = hit_node(store, entry.root, point, Affine::IDENTITY) {
            return SceneHit {
                node: Some(id),
                mask: None,
                layer: Some(entry.root),
                top,
            };
        }
        if entry.spec.is_modal() {
            return SceneHit {
                node: None,
                mask: Some(entry.root),
                layer: None,
                top,
            };
        }
    }
    SceneHit {
        node: hit_node(store, store.root(), point, Affine::IDENTITY),
        mask: None,
        layer: None,
        top,
    }
}

/// 世界坐标 → 实体局部坐标（含祖先链与自身的变换）；退化矩阵不可命中，返回 `None`。
///
/// 命中在内部走增量矩阵避免重复计算，但"变换原点 = 布局盒左上角"这条约定只有
/// [`Style::transform_matrix`] 一份；行为层需要判断"指针是否在本节点盒内"时也必须用它，
/// 不能直接拿世界坐标去比 `layout.bounds()`。
#[must_use]
pub fn world_to_local(store: &Dom, id: Element, point: Point) -> Option<Point> {
    let mut to_local = Affine::IDENTITY;
    let mut current = Some(id);
    // 从目标往上收集，再从根往下复合：祖先的逆变换必须左乘在更近的祖先之前。
    let mut chain = Vec::new();
    while let Some(node) = current {
        chain.push(node);
        current = store.parent_of(node);
    }
    for node in chain.iter().rev() {
        let node = store.get(*node)?;
        if let Some(world) = node.style().transform_matrix(node.layout.origin) {
            if world.determinant().abs() <= f64::EPSILON {
                return None;
            }
            to_local = world.inverse() * to_local;
        }
    }
    Some(to_local * point)
}

fn hit_node(store: &Dom, id: Element, point: Point, to_local: Affine) -> Option<Element> {
    let node = store.get(id)?;
    if node.style().is_invisible() {
        return None;
    }
    // inert 是**子树**语义：父节点禁用后，整棵子树的图元都不能被命中。
    if node.style().visual.pointer_events == PointerEvents::None {
        return None;
    }
    // 世界坐标 → 本节点局部坐标：每层左乘本节点的逆变换。
    let to_local = match node.style().transform_matrix(node.layout.origin) {
        None => to_local,
        Some(world) => {
            if world.determinant().abs() <= f64::EPSILON {
                return None;
            }
            world.inverse() * to_local
        }
    };
    let local = to_local * point;
    // 命中只看布局盒：聚焦环 / 阴影是绘制外扩，不应该扩大可点击区域。
    let rect = node.layout.bounds();
    let inside = rect.contains(local);
    let clips = node.data.kind() == Kind::ScrollView;

    if !(clips && !inside) {
        // 祖先链无变换且子树内也无变换时，命中点仍在布局坐标系里：可以用子树包围盒
        // 直接跳过无关分支。任一处有变换，布局盒与命中位置就不在同一空间，退回全遍历
        // （正确性优先）；子树是否含变换由布局写回自底向上聚合（`Layout::subtree_has_transform`）。
        let prune = is_identity(&to_local);
        // 绘制序是"按 z 升序稳定排序 + 声明序"，命中必须逐层回退：
        // 从最高 z 组开始，组内按声明序逆序；该组全部落空才降一层。
        // 只试最大 z 会漏掉"高 z 兄弟没盖住这个点、低 z 兄弟盖住了"的情形。
        let mut ceiling: Option<i32> = None;
        loop {
            let mut level: Option<i32> = None;
            for child in &node.children {
                let Some(child_node) = store.get(*child) else {
                    debug_assert!(false, "子实体必须存在：结构协调只复用或删除整棵子树");
                    continue;
                };
                let z = child_node.style().visual.z_index;
                if ceiling.is_some_and(|limit| z >= limit) {
                    continue;
                }
                level = Some(level.map_or(z, |best: i32| best.max(z)));
            }
            let Some(z) = level else { break };
            for child in node.children.iter().rev() {
                let Some(child_node) = store.get(*child) else { continue };
                if child_node.style().visual.z_index != z {
                    continue;
                }
                if prune && !child_node.layout.subtree_has_transform {
                    let subtree = child_node.layout.subtree_bounds();
                    if subtree.width() > 0.0 && subtree.height() > 0.0 && !subtree.contains(point) {
                        continue;
                    }
                }
                if let Some(hit) = hit_node(store, *child, point, to_local) {
                    return Some(hit);
                }
            }
            ceiling = Some(z);
        }
    }

    if matches!(node.data.kind(), Kind::Text | Kind::Image | Kind::Icon) {
        return None;
    }
    inside.then_some(id)
}
