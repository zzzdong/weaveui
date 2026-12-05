//! 自定义标签：把业务控件挂进 XML 词表（`<Terminal/>` 之类）。
//!
//! 注册是 UI 线程内的：`markup::build` 与 `Component::build` 同线程执行，因此注册表
//! 用 `thread_local`，工厂闭包可以捕获 `Rc` / `Sender` 等非 `Send` 状态。
//!
//! 工厂负责建出控件并返回 [`CustomWidget`] 句柄；XML 的样式属性由工厂在
//! **控件自己的 `Ctx`** 里合并（根节点归属挂载进来的子实例，宿主不能直写）。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::dom::Element;
use crate::widget::Ctx;

// CustomWidget trait 已迁到 widget::controls::util，这里 re-export 保持公开 API 路径不变。
pub use crate::widget::controls::util::CustomWidget;

/// 标签 → 控件工厂。参数：宿主 `Ctx`、父节点、原始属性表。
pub type CustomFactory = Rc<dyn for<'a, 'b> Fn(&'a mut Ctx<'b>, Element, &[(String, String)]) -> Box<dyn CustomWidget>>;

thread_local! {
    static FACTORIES: RefCell<HashMap<String, CustomFactory>> = RefCell::new(HashMap::new());
}

/// 注册一个自定义标签（同名后注册覆盖先注册）。
///
/// 必须在 UI 线程、`markup::build` 之前调用。
pub fn register_custom(tag: &str, factory: CustomFactory) {
    FACTORIES.with(|factories| {
        factories.borrow_mut().insert(tag.to_owned(), factory);
    });
}

/// 注销自定义标签。
pub fn unregister_custom(tag: &str) {
    FACTORIES.with(|factories| {
        factories.borrow_mut().remove(tag);
    });
}

/// 查表并构造；未注册返回 `None`（由 `build` 报 panic）。
pub(crate) fn build(
    cx: &mut Ctx<'_>,
    parent: Element,
    tag: &str,
    attrs: &[(String, String)],
) -> Option<Box<dyn CustomWidget>> {
    let factory = FACTORIES.with(|factories| factories.borrow().get(tag).cloned())?;
    Some(factory(cx, parent, attrs))
}
