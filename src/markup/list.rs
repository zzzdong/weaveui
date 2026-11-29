//! 重复区绑定：按 key 复用行，只增删改，不重建整表。
//!
//! 这是全项目唯一需要"对齐"的地方，但它的作用域被严格限定在**一个容器 + 一种行视图**
//! 之内：不碰兄弟节点、不做跨子树 diff、没有 key 体系渗透到 DOM 或事件里。
//!
//! 语义：
//! - key 相同 → 复用行（保持节点与行内输入/滚动/悬停状态），只把新数据写进绑定；
//! - key 新增 → `build` 一行；
//! - key 消失 → 删掉行子树；
//! - 顺序变化 → 只移动位置真的变了的行（`insert_before`），append 场景零移动。

use std::any::Any;

use crate::dom::Element;
use crate::widget::Ctx;

/// 行 key：类型擦除后仍做**精确相等**比较（不是哈希，不存在撞车）。
///
/// 实现是通配的（`T: Any + PartialEq + Clone`），所以 `i64` / `String` / `Arc<str>`
/// 直接可用。key 必须是 `'static`。
pub trait RowKey: Any {
    /// 是否等于另一个（已擦除的）key。
    fn same(&self, other: &dyn RowKey) -> bool;
}

impl<T: Any + PartialEq> RowKey for T {
    fn same(&self, other: &dyn RowKey) -> bool {
        // 类型擦除后的向下转型；类型不同就是不同的 key。
        <dyn Any>::downcast_ref::<T>(other as &dyn Any) == Some(self)
    }
}

/// 行视图：绑定层只需要知道根节点（用于移动与删除）。
pub trait RowView {
    /// 行的根节点。
    fn root(&self) -> Element;
}

/// 一个重复区：容器节点 + 当前行（key 与行视图）。
pub struct ListBinder<V> {
    container: Element,
    rows: Vec<(Box<dyn RowKey>, V)>,
}

impl<V: RowView> ListBinder<V> {
    /// 在 `container` 下维护一列行。
    #[must_use]
    pub fn new(container: Element) -> Self {
        Self {
            container,
            rows: Vec::new(),
        }
    }

    /// 当前行数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// 是否没有行。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 容器节点。
    #[must_use]
    pub fn container(&self) -> Element {
        self.container
    }

    /// 按下标读一行（顺序即 DOM 顺序）。
    #[must_use]
    pub fn row(&self, index: usize) -> Option<&V> {
        self.rows.get(index).map(|(_, row)| row)
    }

    /// 逐行可变遍历（事件转发 / 主题同步）。
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.rows.iter_mut().map(|(_, row)| row)
    }

    /// 按节点反查 `(行下标, 行的动作)`。
    pub fn lookup<R>(&self, node: Element, probe: impl Fn(&V, Element) -> Option<R>) -> Option<(usize, R)> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(index, (_, row))| probe(row, node).map(|found| (index, found)))
    }

    /// 按 key 对齐整列：复用 → 新建 → 删除 → 重排。
    ///
    /// `key` 从数据项取 key；`build` 建一行；`apply` 把数据项写进行内绑定。
    /// 注意 `apply` 对**每一行都会跑**（包括复用的行）：DOM 写入幂等，未变化的字段
    /// 不产生失效，所以行内不需要脏位。
    pub fn sync<T, K: RowKey>(
        &mut self,
        cx: &mut Ctx<'_>,
        items: &[T],
        key: impl Fn(&T) -> K,
        build: impl Fn(&mut Ctx<'_>, Element) -> V,
        apply: impl Fn(&mut V, &mut Ctx<'_>, &T),
    ) {
        // 旧顺序只留节点：用于"位置没变就不动"的判定。
        let previous: Vec<Element> = self.rows.iter().map(|(_, row)| row.root()).collect();
        let mut old = std::mem::take(&mut self.rows);
        let mut next: Vec<(Box<dyn RowKey>, V)> = Vec::with_capacity(items.len());

        for item in items {
            let wanted: Box<dyn RowKey> = Box::new(key(item));
            let reused = old.iter().position(|(existing, _)| existing.same(wanted.as_ref()));
            let mut row = match reused {
                Some(index) => old.remove(index).1,
                None => build(cx, self.container),
            };
            apply(&mut row, cx, item);
            next.push((wanted, row));
        }

        // 从尾往前落位：后面的行已经在最终位置，`before` 才可靠。
        for index in (0..next.len()).rev() {
            let node = next[index].1.root();
            if previous.get(index) == Some(&node) {
                continue;
            }
            let before = next.get(index + 1).map(|(_, row)| row.root());
            cx.insert_before(self.container, node, before);
        }

        // 删掉消失的行（放在重排之后，避免旧行干扰 before 的定位）。
        for (_, row) in old {
            cx.remove(row.root());
        }

        self.rows = next;
    }
}
