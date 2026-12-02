//! 响应式值源：`Ref<T>` + 版本号。
//!
//! `Ref` 只记版本，不持有写 DOM 的闭包：`set` 发生在命令里，此刻只有 `&mut VM`；
//! 由宏生成的 View 在帧末扫描版本，再经 `Ctx` 写回节点。写入始终收在有 `Ctx`
//! 的那一步，避免重入与「谁能在什么时候写 DOM」被打散。
//!
//! 纯代码模式不需要它：控件句柄本来就是 `set_xxx(cx, ...)` 直写。

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

/// 单线程 UI 内的可观察值：多个句柄共享同一份数据与版本号。
pub struct Ref<T> {
    value: Rc<RefCell<T>>,
    version: Rc<Cell<u64>>,
}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        Self {
            value: Rc::clone(&self.value),
            version: Rc::clone(&self.version),
        }
    }
}

impl<T: Default> Default for Ref<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: fmt::Debug> fmt::Debug for Ref<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Ref")
            .field("value", &self.value)
            .field("version", &self.version)
            .finish()
    }
}

impl<T> Ref<T> {
    /// 建一个可观察值。
    pub fn new(value: T) -> Self {
        Self {
            value: Rc::new(RefCell::new(value)),
            version: Rc::new(Cell::new(0)),
        }
    }

    /// 就地修改并记一次版本变化（即使闭包没改值也记，保持语义简单可预测）。
    pub fn update(&self, change: impl FnOnce(&mut T)) {
        change(&mut self.value.borrow_mut());
        self.version.set(self.version.get() + 1);
    }

    /// 版本号句柄（由 `#[view_model]` 生成的绑定表使用）。
    #[doc(hidden)]
    #[must_use]
    pub fn version(&self) -> Rc<Cell<u64>> {
        Rc::clone(&self.version)
    }
}

impl<T: Clone> Ref<T> {
    /// 读当前值（按需克隆；不会钝化版本号）。
    #[must_use]
    pub fn get(&self) -> T {
        self.value.borrow().clone()
    }

    /// 写新值并记一次版本变化。
    pub fn set(&self, value: T) {
        *self.value.borrow_mut() = value;
        self.version.set(self.version.get() + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::Ref;

    #[test]
    fn clones_share_value_and_version() {
        let first = Ref::new(1_i64);
        let second = first.clone();
        assert_eq!(second.get(), 1);
        first.set(7);
        assert_eq!(second.get(), 7);
        assert_eq!(second.version().get(), 1);
    }

    #[test]
    fn set_and_update_each_bump_once() {
        let value = Ref::new(vec![1, 2]);
        assert_eq!(value.version().get(), 0);
        value.update(|items| items.push(3));
        assert_eq!(value.get(), vec![1, 2, 3]);
        assert_eq!(value.version().get(), 1);
        value.set(vec![9]);
        assert_eq!(value.version().get(), 2);
    }
}
