//! 输入策略的纯查询：焦点范围、焦点落点、指针形状与滚动条命中。
//!
//! 这里只读实体表并回答“这次输入该落到哪里”，不改运行时状态、不排帧。
//! 主循环保留派发与状态迁移（`dispatch` / `apply_focus` / `update_hover`），
//! 但“查谁”和“怎么改”不再混在同一个文件里。

use crate::dom::scrollbar::metrics;
use crate::dom::{Cursor, Display, Dom, Element, Kind, PointerEvents, PrimitiveState};
use crate::geom::Point;

/// 可聚焦实体（深度优先 = 声明顺序）。模态打开时只在顶层浮层内循环。
pub(super) fn focusables(store: &Dom) -> Vec<Element> {
    fn walk(store: &Dom, id: Element, out: &mut Vec<Element>) {
        let Some(node) = store.get(id) else {
            return;
        };
        // 隐藏子树整体不可交互：祖先 display:none 时不再向下找焦点。
        // 与 [`passive_capture`] 保持同一份可见性判定。
        if node.style().layout.display == Display::None {
            return;
        }
        if node.data.kind() == Kind::TextInput && node.style().visual.pointer_events != PointerEvents::None {
            out.push(id);
        }
        for child in store.children(id) {
            walk(store, *child, out);
        }
    }

    let mut out = Vec::new();
    let start = store.top_modal_root().unwrap_or_else(|| store.root());
    walk(store, start, &mut out);
    out
}

/// 第一个被动键盘捕获面（终端 / 自绘画布的输入焦点）。
///
/// 与 [`focusables`] 同一份可见性判定；只匹配 `passive: true` 的输入框。
/// 用在"连接建立后把键盘交给终端"这类场景：宿主不持有实体 id，也不该自己爬实体表。
pub(super) fn passive_capture(store: &Dom) -> Option<Element> {
    fn walk(store: &Dom, id: Element) -> Option<Element> {
        let node = store.get(id)?;
        // 隐藏子树整体不可交互：祖先 display:none 时不再向下找捕获面。
        if node.style().layout.display == Display::None {
            return None;
        }
        if matches!(&node.data, crate::dom::NodeData::TextInput { passive: true, .. })
            && node.style().visual.pointer_events != PointerEvents::None
        {
            return Some(id);
        }
        store.children(id).iter().find_map(|child| walk(store, *child))
    }

    let start = store.top_modal_root().unwrap_or_else(|| store.root());
    walk(store, start)
}

/// 点击落点能否接管键盘焦点（沿祖先链找最近的输入框）。
pub(super) fn focus_target(store: &Dom, start: Element) -> Option<Element> {
    let mut current = Some(start);
    while let Some(id) = current {
        let node = store.get(id)?;
        if node.data.kind() == Kind::TextInput {
            return Some(id);
        }
        current = node.parent;
    }
    None
}

/// 指针形状：命中的实体自己没定就一直往上找（容器给整块区域定光标）。
pub(super) fn cursor_for(store: &Dom, start: Option<Element>) -> Cursor {
    let mut current = start;
    while let Some(id) = current {
        let Some(node) = store.get(id) else {
            break;
        };
        let cursor = node.style().visual.cursor;
        if cursor != Cursor::Default {
            return cursor;
        }
        current = node.parent;
    }
    Cursor::Default
}

/// 指针落在哪个滚动容器的滚动条上（从命中节点往上找最近的一个）。
///
/// 滚动条不是 DOM 节点：绘制、命中、拖动换算共用 `node::scrollbar` 的度量。
pub(super) fn scrollbar_at(store: &Dom, pointer: Point, hit: Option<Element>) -> Option<Element> {
    let mut current = hit;
    while let Some(id) = current {
        let node = store.get(id)?;
        if let Some((axis, scrollbar)) = node.data.scroll()
            && let PrimitiveState::ScrollView(scroll) = &node.state.primitive
            && let Some(bar) = metrics(
                node.layout.bounds(),
                node.layout.content_size,
                scroll.offset,
                axis,
                scrollbar,
            )
            && bar.contains(pointer)
        {
            return Some(id);
        }
        current = node.parent;
    }
    None
}
