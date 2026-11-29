//! 浮层交互策略：把 Esc / 遮罩 / 点外部 / 模态焦点陷阱从帧主循环里抽出来。
//!
//! 这是一组**纯函数**：只读实体表与命中结果，产出动作值；不写运行时状态、不排帧。
//! `run_frame` 只负责按动作投递关闭请求、丢弃事件、收住按下 / 捕获状态。

use crate::dom::{Dom, Element, KEY_ESCAPE, RawEventKind, SceneHit};

/// 一个事件里浮层相关的动作。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverlayAction {
    /// 请求关闭的浮层（声明 key）；关不关由 Widget 自己决定。
    pub dismiss: Option<Element>,
    /// 事件被浮层消费（Esc / 模态焦点陷阱）：直接丢弃，不改指针状态。
    pub consumed: bool,
    /// 遮罩吞掉了指针 / 滚轮：丢弃事件并收住按下 / 捕获状态。
    pub blocked_by_mask: bool,
}

/// 解释一条原始事件的浮层语义。
///
/// `targeted` 表示事件只送到键盘焦点（Element / IME），由帧循环按事件种类判定；
/// 遮罩只拦指针与滚轮，不拦已经落在浮层内输入框上的按键。
#[must_use]
pub fn resolve(
    kind: &RawEventKind,
    hint: Option<Element>,
    hit: &SceneHit,
    store: &Dom,
    targeted: bool,
) -> OverlayAction {
    let top = hit
        .top
        .and_then(|key| store.overlays().iter().find(|entry| entry.root == key));
    let mut action = OverlayAction::default();

    // 1. Esc 只看栈顶浮层：模态打开时焦点已交出，不能依赖 hint。
    if let RawEventKind::KeyPress { name, .. } = kind
        && name.as_ref() == KEY_ESCAPE
        && let Some(entry) = top
        && entry.spec.dismiss.allows_escape()
    {
        action.dismiss = Some(entry.root);
        action.consumed = true;
        return action;
    }

    // 2. 键盘 / IME 只送到顶层模态浮层里的焦点（焦点陷阱）。
    if targeted
        && let Some(root) = store.top_modal_root()
        && !hint.is_some_and(|id| store.belongs_to(id, root))
    {
        action.consumed = true;
        return action;
    }

    let pointer_down = matches!(kind, RawEventKind::PointerDown { .. });

    // 3. 遮罩 = 命中屏障：吞掉指针 / 滚轮，按下时按策略请求关闭。
    if let Some(key) = hit.mask {
        let allows_outside = store
            .overlays()
            .iter()
            .find(|entry| entry.root == key)
            .is_some_and(|entry| entry.spec.dismiss.allows_outside());
        if pointer_down && allows_outside {
            action.dismiss = Some(key);
        }
        if !targeted {
            action.blocked_by_mask = true;
        }
        return action;
    }

    // 4. 非模态浮层：点它外面同样请求关闭，但事件照常落到下层。
    if pointer_down
        && let Some(entry) = top
        && entry.spec.dismiss.allows_outside()
        && hit.layer != hit.top
    {
        action.dismiss = Some(entry.root);
    }
    action
}
