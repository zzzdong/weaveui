//! 稳定身份：DOM 节点与 Widget 实例。
//!
//! 这是叶子模块：`dom` 与 `widget` 都依赖它，它不依赖任何业务层。
//! 句柄带代际，槽位复用会同时提升代际，因此旧句柄永不命中新节点/新实例。

use std::fmt;

slotmap::new_key_type! {
    /// DOM 节点的稳定身份（跨帧保留，带 generation）。
    ///
    /// **crate 内部**：业务面只看到不透明的 `dom::Element`。`NodeId` 不出现在任何
    /// 公开 API 的签名里，外部无法命名或构造它。
    pub(crate) struct NodeId;
}

impl NodeId {
    /// 位表示：布局引擎用 `u64` 携带节点 id，不依赖 slotmap 的 key 类型。
    #[must_use]
    pub(crate) fn to_bits(self) -> u64 {
        slotmap::Key::data(&self).as_ffi()
    }

    /// 从位表示还原；非法位模式得到的是不存在的 key，查表会返回 `None`。
    #[must_use]
    pub(crate) fn from_bits(bits: u64) -> Self {
        let data: slotmap::KeyData = slotmap::KeyData::from_ffi(bits);
        data.into()
    }
}

/// Widget 实例的稳定身份：`(槽位下标, 代际)`。
///
/// 它由 Widget 实例表独占创建（`widget::Arena`）：发号与入表解耦，所以
/// `ctx.attach` 在派发期就能返回**真 id**，入表推迟到本批派发结束
/// （等价 Bevy 的 `reserve_entity` + 命令 flush）。
///
/// 槽位复用会同时提升代际，因此旧 id 永不命中新实例；`null()` 与任何真实 id 都不相等。
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId {
    index: u32,
    generation: u32,
}

impl WidgetId {
    /// 从未分配过实例的槽位的初始代际。
    pub const INITIAL_GENERATION: u32 = 0;

    /// 空 id：与任何真实 id 都不相等，查表必然失败。
    #[must_use]
    pub const fn null() -> Self {
        Self {
            index: u32::MAX,
            generation: u32::MAX,
        }
    }

    /// 是否为空 id。
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.index == u32::MAX
    }

    /// 由实例表发号时构造；公开面不提供，避免绕过代际。
    #[must_use]
    pub(crate) const fn from_parts(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    /// 槽位下标（诊断与测试用，不参与身份比较）。
    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }

    /// 槽位代际（诊断与测试用，不参与身份比较）。
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl Default for WidgetId {
    fn default() -> Self {
        Self::null()
    }
}

impl fmt::Debug for WidgetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_null() {
            return f.write_str("WidgetId(null)");
        }
        write!(f, "WidgetId({}v{})", self.index, self.generation)
    }
}

#[cfg(test)]
mod tests {
    use slotmap::Key as _;

    use super::*;

    #[test]
    fn node_id_survives_bit_roundtrip() {
        let id = NodeId::from_bits(0x0123_4567_89ab_cdef);
        assert_eq!(id.to_bits(), 0x0123_4567_89ab_cdef);
        assert_eq!(NodeId::from_bits(id.to_bits()), id);
    }

    #[test]
    fn null_node_is_distinct_from_a_generated_node() {
        assert!(NodeId::null().is_null());
        assert_ne!(NodeId::null(), NodeId::from_bits(1));
    }

    #[test]
    fn widget_id_is_a_generation_tagged_identity() {
        let first = WidgetId::from_parts(3, 0);
        assert_eq!(first.index(), 3);
        assert_eq!(first.generation(), 0);
        assert_ne!(first, WidgetId::from_parts(3, 1), "同槽位不同代际是两个实例");
        assert_ne!(first, WidgetId::from_parts(4, 0));
        assert_ne!(first, WidgetId::null(), "空 id 不与任何真实 id 相等");
        assert!(WidgetId::null().is_null());
        assert_eq!(WidgetId::default(), WidgetId::null());
        assert_eq!(format!("{first:?}"), "WidgetId(3v0)");
    }
}
