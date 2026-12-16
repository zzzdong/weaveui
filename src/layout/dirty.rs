//! 布局脏边界：把「被改动的节点」收敛成「必须重排的根」。
//!
//! 这是布局规则，不属于协调层：子节点尺寸变化后，兄弟位置由父的 flex 分配决定，
//! 父不重排就会重叠；而「两轴尺寸已定」的祖先不再依赖内容，冒泡必须在那里停下。
//!
//! 谁改状态谁报告脏节点（`Dom` 写入即上报），这里只做边界收敛，是唯一实现。

use std::collections::HashSet;

use crate::dom::{Dom, Element, PositionType};

/// 把「待重排节点」收敛成布局边界：脏节点自身 + 它到最近「两轴尺寸已定」祖先（含）的祖先链。
#[must_use]
pub fn lift(dom: &Dom, dirty: &[Element]) -> Vec<Element> {
    let mut seen = HashSet::with_capacity(dirty.len() * 2);
    let mut out: Vec<Element> = Vec::with_capacity(dirty.len() * 2);
    for id in dirty {
        // 绝对定位节点的位置与尺寸都由父的 flex 分配（`inset` 也在那里应用），
        // 单独重排它自己改不动几何，所以冒泡起点直接上移一层。
        let mut current = *id;
        if is_absolute(dom, current)
            && let Some(parent) = dom.parent_of(current)
        {
            current = parent;
        }
        loop {
            if seen.insert(current) {
                out.push(current);
            }
            if current == dom.root() {
                break;
            }
            let Some(parent) = dom.parent_of(current) else {
                break;
            };
            // 父节点必须加入脏集合：即使父节点两轴已定，它的 flex 布局仍需重新计算
            // 绝对定位子节点的 inset/位置，否则子节点几何不会更新。
            if seen.insert(parent) {
                out.push(parent);
            }
            // 两轴已定的祖先不再依赖内容尺寸，冒泡到此为止。
            if axes_are_defined(dom, parent) {
                break;
            }
            current = parent;
        }
    }
    out
}

/// 是否为绝对定位节点。
fn is_absolute(dom: &Dom, id: Element) -> bool {
    dom.get(id)
        .is_some_and(|node| node.style().layout.position == PositionType::Absolute)
}

/// 声明里两轴是否都给了确定长度（布局脏冒泡的停止条件）。
fn axes_are_defined(dom: &Dom, id: Element) -> bool {
    dom.get(id).is_some_and(|node| {
        let layout = &node.style().layout;
        layout.width.is_defined() && layout.height.is_defined()
    })
}
