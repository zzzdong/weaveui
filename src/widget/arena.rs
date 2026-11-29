//! Widget 实例表：可**预留 id** 的带代际 arena。
//!
//! `WidgetTree` 为什么不能用 `SlotMap`：`insert` 必须 `&mut self`，而 `on_command` / `tick`
//! 期间 Widget 正被实例表借出，于是"widget 内部挂载子组件"拿不到真 id，只能返回句柄、
//! 入表推迟。这里把**发号**从**入表**里拆出来：
//!
//! ```text
//! 发号（reserve）  Rc<RefCell<IdSpace>>    ← 只动空闲链与高水位，不碰槽位
//! 入表（insert）   &mut Arena<T>           ← 派发结束后按预留 id 写入
//! ```
//!
//! 两条路径共用同一个 `IdSpace`，所以预留 id 与普通插入永不撞号；槽位回收时
//! **代际 +1**，旧 id 因此不会命中复用后的新实例。
//!
//! 与 `slotmap::SlotMap` 的语义对照：`get` / `get_mut` / `remove` / `keys` / `iter` /
//! `len` 一致，`insert` 多了一条"先 `reserve` 后 `insert_reserved`"的形态。

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::dom::WidgetId;

/// 发号状态：与存储解耦，因此可以在值被借出时调用。
#[derive(Default)]
struct IdSpace {
    /// 已作废、可复用的槽位：`(下标, 代际)`，由 `remove` 写入。
    idle: Vec<(u32, u32)>,
    /// 高水位：空闲链为空时从这里取一个**从未用过**的下标。
    next: u32,
}

impl IdSpace {
    fn take(&mut self) -> WidgetId {
        match self.idle.pop() {
            Some((index, generation)) => WidgetId::from_parts(index, generation),
            None => {
                let index = self.next;
                self.next = index.checked_add(1).expect("WidgetId 槽位下标耗尽");
                WidgetId::from_parts(index, WidgetId::INITIAL_GENERATION)
            }
        }
    }

    fn recycle(&mut self, index: u32, generation: u32) {
        self.idle.push((index, generation));
    }
}

/// 发号器：`WidgetTree` 在借出实例表**之前**克隆一份交给 `Ctx`，
/// 于是 Widget 在派发期也能拿到真 id。
#[derive(Clone)]
pub(crate) struct Reserver {
    ids: Rc<RefCell<IdSpace>>,
}

impl Reserver {
    /// 预留一个 id：只发号、不写值。调用方必须在同一批派发结束前
    /// [`Arena::insert_reserved`] 或让它作废（不写值 = 该 id 永不命中）。
    pub(crate) fn reserve(&self) -> WidgetId {
        self.ids.borrow_mut().take()
    }
}

impl fmt::Debug for Reserver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Reserver")
    }
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// 带代际的实例表：`Vec` 下标即槽位，遍历顺序即槽位顺序（跳过空槽）。
pub(crate) struct Arena<T> {
    ids: Rc<RefCell<IdSpace>>,
    slots: Vec<Slot<T>>,
}

impl<T> Arena<T> {
    pub(crate) fn new() -> Self {
        Self {
            ids: Rc::new(RefCell::new(IdSpace::default())),
            slots: Vec::new(),
        }
    }

    /// 克隆一份发号器（不复制存储）。
    pub(crate) fn reserver(&self) -> Reserver {
        Reserver {
            ids: Rc::clone(&self.ids),
        }
    }

    /// 发号并立刻写入。
    #[cfg(test)]
    pub(crate) fn insert(&mut self, value: T) -> WidgetId {
        let id = self.ids.borrow_mut().take();
        let placed = self.insert_reserved(id, value);
        debug_assert!(placed, "刚发出的 id 必然可写入");
        id
    }

    /// 按预留 id 写入；id 已过期或槽位已被占用时返回 `false`（值被丢弃）。
    pub(crate) fn insert_reserved(&mut self, id: WidgetId, value: T) -> bool {
        if id.is_null() {
            return false;
        }
        let index = id.index() as usize;
        // 预留可以乱序入表（同一批里先挂 B 再挂 A）：中间的空槽位是**从未用过**的下标，
        // 代际必然是初始值，因此按初始代际补齐即可，不会与任何预留 id 冲突。
        while self.slots.len() <= index {
            self.slots.push(Slot {
                generation: WidgetId::INITIAL_GENERATION,
                value: None,
            });
        }
        let slot = &mut self.slots[index];
        if slot.generation != id.generation() || slot.value.is_some() {
            return false;
        }
        slot.value = Some(value);
        true
    }

    pub(crate) fn get(&self, id: WidgetId) -> Option<&T> {
        let slot = self.slots.get(id.index() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.value.as_ref()
    }

    pub(crate) fn get_mut(&mut self, id: WidgetId) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.value.as_mut()
    }

    pub(crate) fn contains(&self, id: WidgetId) -> bool {
        self.get(id).is_some()
    }

    /// 删除并回收槽位：代际 +1 后进空闲链，旧 id 从此失效。
    pub(crate) fn remove(&mut self, id: WidgetId) -> Option<T> {
        let index = id.index() as usize;
        let slot = self.slots.get_mut(index)?;
        if slot.generation != id.generation() {
            return None;
        }
        let value = slot.value.take()?;
        let generation = slot.generation.wrapping_add(1);
        slot.generation = generation;
        // 代际绕回到初始值时**不回收**该槽位：否则 2³² 代之前的 id 会重新命中，
        // 代际安全就不再是绝对的。代价是该下标从此闲置。
        if generation != WidgetId::INITIAL_GENERATION {
            self.ids.borrow_mut().recycle(id.index(), generation);
        }
        Some(value)
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = WidgetId> + '_ {
        self.iter().map(|(id, _)| id)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (WidgetId, &T)> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let value = slot.value.as_ref()?;
            Some((WidgetId::from_parts(index as u32, slot.generation), value))
        })
    }

    /// 存活实例数（O(n)：不额外维护计数器，避免与槽位状态漂移）。
    pub(crate) fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.value.is_some()).count()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.slots.iter().all(|slot| slot.value.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(arena: &Arena<u32>) -> Vec<u32> {
        arena.iter().map(|(_, value)| *value).collect()
    }

    /// 测试里也走真实入口：发号器是 `WidgetTree` 借出表格时唯一能用的那部分。
    fn reserve(arena: &Arena<u32>) -> WidgetId {
        arena.reserver().reserve()
    }

    #[test]
    fn reserved_id_resolves_only_after_the_value_is_written() {
        let mut arena = Arena::new();
        let id = reserve(&arena);

        assert!(!arena.contains(id), "发号不等于入表");
        assert_eq!(arena.get(id), None);
        assert_eq!(arena.len(), 0);

        assert!(arena.insert_reserved(id, 7));
        assert_eq!(arena.get(id), Some(&7));
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn out_of_order_reservations_do_not_steal_each_other_s_slots() {
        let mut arena = Arena::new();
        let first = reserve(&arena);
        let second = reserve(&arena);
        assert_ne!(first, second);

        // 同一批派发里后发的先入表：中间的空槽位不能破坏先发的 id。
        assert!(arena.insert_reserved(second, 2));
        assert!(arena.insert_reserved(first, 1));

        assert_eq!(arena.get(first), Some(&1));
        assert_eq!(arena.get(second), Some(&2));
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn recycled_slot_bumps_generation_and_kills_the_stale_id() {
        let mut arena = Arena::new();
        let old = arena.insert(1);
        assert_eq!(arena.remove(old), Some(1));
        assert!(!arena.contains(old));

        let new = arena.insert(2);
        assert_eq!(new.index(), old.index(), "空闲槽位必须复用，否则内存只增不减");
        assert_ne!(new.generation(), old.generation(), "复用必须提升代际");
        assert_ne!(new, old);

        assert_eq!(arena.get(new), Some(&2));
        assert_eq!(arena.get(old), None, "旧 id 永不命中新实例");
        assert_eq!(arena.remove(old), None, "旧 id 删不掉新实例");
        assert!(arena.contains(new), "误删尝试不能破坏现存实例");
    }

    #[test]
    fn reserved_slot_is_not_lost_after_removal() {
        let mut arena = Arena::new();
        let first = arena.insert(1);
        arena.remove(first);

        // 空闲槽位来自 `remove`，预留路径必须能用它（而不是只走高水位）。
        let reserved = reserve(&arena);
        assert_eq!(reserved.index(), first.index());
        assert!(arena.insert_reserved(reserved, 9));
        assert_eq!(arena.get(reserved), Some(&9));
    }

    #[test]
    fn insert_reserved_rejects_null_and_a_double_write() {
        let mut arena = Arena::new();
        let live = arena.insert(1);
        assert!(!arena.insert_reserved(live, 2), "同一 id 不能写两次");
        assert_eq!(arena.get(live), Some(&1), "拒绝写入不能破坏原值");
        assert!(!arena.insert_reserved(WidgetId::null(), 5), "空 id 不能入表");
    }

    #[test]
    fn iteration_is_slot_ordered_and_skips_vacant_slots() {
        let mut arena = Arena::new();
        let first = arena.insert(10);
        let second = arena.insert(20);
        let third = arena.insert(30);
        assert_eq!(ids(&arena), vec![10, 20, 30], "遍历顺序 = 槽位顺序");
        assert_eq!(arena.keys().collect::<Vec<_>>(), vec![first, second, third]);

        arena.remove(first);
        assert_eq!(ids(&arena), vec![20, 30], "空槽位被跳过");
        assert_eq!(arena.len(), 2);

        // 复用的槽位回到它原来的位置，而不是排到末尾。
        let reused = arena.insert(40);
        assert_eq!(reused.index(), first.index());
        assert_eq!(ids(&arena), vec![40, 20, 30]);
    }

    #[test]
    fn get_mut_only_touches_the_addressed_slot() {
        let mut arena = Arena::new();
        let first = arena.insert(1);
        let second = arena.insert(2);
        *arena.get_mut(first).expect("存在") = 11;
        assert_eq!(arena.get(first), Some(&11));
        assert_eq!(arena.get(second), Some(&2));
        assert_eq!(arena.get_mut(WidgetId::null()), None);
    }

    #[test]
    fn empty_arena_reports_empty() {
        let arena: Arena<u32> = Arena::new();
        assert!(arena.is_empty());
        assert_eq!(arena.len(), 0);
        assert!(arena.keys().next().is_none());
    }
}
