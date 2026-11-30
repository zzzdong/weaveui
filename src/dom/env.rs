//! 依赖倒置：core 定义能力接口，上层（Runtime）实现。
//!
//! 原语行为需要字形命中、剪贴板与滚动范围；能力经本模块倒置注入，
//! `dom` 不得依赖 `scene` / `platform` / `runtime` / `widget`（编辑器底座
//! `editor` 复用 parley 是明确豁免，见 `docs/WIDGET-DOM.md`）。

use std::sync::Arc;

/// 原语行为可用的宿主能力。
///
/// 这是**本次派发目标的能力快照**，不是全局服务定位器：原语只会问自己，
/// 所以接口不带实体 id。将来若真的需要跨实体查询，另开一个明确的能力接口，
/// 而不是把 id 参数加回来再让实现全部忽略（那会让契约在说谎）。
///
/// 界面上的**读取**能力放这里（光标定位、剪贴板读、滚动上限）；**写入**能力
/// 不走 trait——写剪贴板是副作用，由原语产出 [`Effect::Clipboard`](super::Effect::Clipboard)
/// 交给 Runtime 在帧边界执行。
///
/// 剪贴板用 `Arc<str>` 而不是 `String`：能力快照在事件冒泡的每一级都会被构造，
/// 克隆句柄不应复制整段文本。
pub trait Env {
    /// 把输入框内容盒内的逻辑坐标换算成字节偏移（parley 二维命中）。
    fn caret_offset(&self, x: f64, y: f64) -> Option<usize>;

    /// 读取系统剪贴板。
    fn clipboard(&self) -> Option<Arc<str>>;

    /// 目标滚动容器的可滚动范围 `(下限, 上限)`。
    fn scroll_extent(&self) -> Option<(f64, f64)>;

    /// 指针是否正按着并捕获在目标实体上（拖拽中）。
    ///
    /// 这是**运行时事实**而不是视觉交互态：按下后焦点已经生效（`Focused`），
    /// 但拖选仍要继续，所以不能靠 `InteractionState::Pressed` 判断。
    fn is_dragging(&self) -> bool;

    /// 运行时时钟（秒，单调递增）。
    ///
    /// 撤销栈的合并窗口靠它；用运行时时钟而不是 `Instant::now()`
    /// 是为了让离屏单测能完全控制时间。
    fn clock(&self) -> f64;

    /// 目标实体上这一次按下的连击次数：1 = 单击，2 = 双击，3 = 三击及以上。
    fn click_count(&self) -> u8;
}

/// 空实现：契约层单测与离屏渲染使用。
#[derive(Debug, Default)]
pub struct NoEnv;

impl Env for NoEnv {
    fn caret_offset(&self, _x: f64, _y: f64) -> Option<usize> {
        None
    }

    fn clipboard(&self) -> Option<Arc<str>> {
        None
    }

    fn scroll_extent(&self) -> Option<(f64, f64)> {
        None
    }

    fn is_dragging(&self) -> bool {
        false
    }

    fn clock(&self) -> f64 {
        0.0
    }

    fn click_count(&self) -> u8 {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_env_is_inert() {
        let env = NoEnv;
        assert_eq!(env.caret_offset(10.0, 0.0), None);
        assert_eq!(env.clipboard(), None);
        assert_eq!(env.scroll_extent(), None);
        assert!(!env.is_dragging());
        assert_eq!(env.clock(), 0.0);
        assert_eq!(env.click_count(), 1);
    }
}
