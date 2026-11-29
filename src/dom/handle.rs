//! 组件层的节点句柄：**对外唯一**的节点身份。
//!
//! `NodeId` 是 `Dom` 内部的 slotmap key（带代际，`pub(crate)`）。业务代码、控件句柄、
//! 事件、命令与挂载 API 一律用 [`Element`]：它不暴露节点表、不能被构造、只能由 `Ctx`
//! 返回并原样传回。这样「结构、样式、几何的唯一真源是 `Dom`」这条约束只属于内核，
//! 不会变成组件作者的必学词汇。
//!
//! 解包（`Element::node`）是 crate 内部的：布局、命中、场景用它，公开 API 不出现 `NodeId`。

use crate::id::NodeId;

/// 一个 DOM 节点的**不透明句柄**。
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Element(NodeId);

impl Element {
    /// 解包成内核句柄（布局 / 命中 / 场景内部用）。
    #[must_use]
    pub(crate) fn node(self) -> NodeId {
        self.0
    }

    /// 占位句柄：不对应任何节点。
    ///
    /// 只给「命令不关心具体节点」的内部构造与单测用；业务代码不该拿到它。
    #[must_use]
    pub(crate) fn null() -> Self {
        Self(NodeId::default())
    }
}

impl Default for Element {
    /// 占位句柄：结构体字段在 `build` 之前用它初始化。
    fn default() -> Self {
        Self::null()
    }
}

impl From<Element> for NodeId {
    fn from(element: Element) -> Self {
        element.0
    }
}

impl From<NodeId> for Element {
    fn from(node: NodeId) -> Self {
        Self(node)
    }
}
