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

/// XML 自定义标签构造出的控件句柄。
///
/// 只暴露绑定层需要的五种写入；控件自身的 tick / 事件 / 命令由它挂载的
/// `Component` 承担，不经过这里。
pub trait CustomWidget: 'static {
    /// 控件根节点。
    fn node(&self) -> Element;

    /// 子元素应该挂到哪个节点（默认根节点）。
    fn content_parent(&self) -> Element {
        self.node()
    }

    /// `text` 绑定。
    fn set_text(&mut self, _cx: &mut Ctx<'_>, _value: &str) {}

    /// 字符串 `value` 绑定。
    fn set_str(&mut self, _cx: &mut Ctx<'_>, _value: &str) {}

    /// 数值 `value` 绑定。
    fn set_number(&mut self, _cx: &mut Ctx<'_>, _value: f64) {}

    /// 布尔绑定（`on` / `checked`）。
    fn set_bool(&mut self, _cx: &mut Ctx<'_>, _value: bool) {}

    /// `disabled` 绑定。
    fn set_enabled(&mut self, _cx: &mut Ctx<'_>, _enabled: bool) {}

    /// `<if test>` 显隐。
    fn set_visible(&mut self, _cx: &mut Ctx<'_>, _visible: bool) {}

    /// 主题切换时的幂等重写（挂载了 `Component` 的控件通常不需要）。
    fn sync(&mut self, _cx: &mut Ctx<'_>) {}
}

/// 标签 → 控件工厂。参数：宿主 `Ctx`、父节点、原始属性表。
pub type CustomFactory =
    Rc<dyn for<'a, 'b> Fn(&'a mut Ctx<'b>, Element, &[(String, String)]) -> Box<dyn CustomWidget>>;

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
