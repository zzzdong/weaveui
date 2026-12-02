//! 写入权：自己的逻辑子树可写，子写父 / 兄弟互写必须 panic。

#![allow(unused_imports)]

mod common;

use common::*;
use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::*;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::*;
// ---- 写入权：自己的逻辑子树 ----

/// 建一个 Div 并把内部节点登记到共享槽位，供其它实例尝试越界写入。
struct Publisher {
    slot: Rc<Cell<Option<Element>>>,
}

impl Component for Publisher {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let inner = cx.create_child(root, NodeData::Div);
        self.slot.set(Some(inner));
        root
    }
}

/// 父实例写子实例的节点：合法。
struct DownWriter {
    slot: Rc<Cell<Option<Element>>>,
}

impl Component for DownWriter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.mount(
            root,
            Publisher {
                slot: Rc::clone(&self.slot),
            },
        );
        let inner = self.slot.get().expect("子实例已建");
        let layout = LayoutStyle {
            width: Length::px(120.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(inner, layout);
        root
    }
}

#[test]
fn parent_may_write_descendant_nodes() {
    let mut runtime = Runtime::new(200, 120);
    let slot = Rc::new(Cell::new(None));
    runtime.mount(DownWriter { slot: Rc::clone(&slot) });
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    assert!(slot.get().is_some(), "子节点应已建立");
}

/// 兄弟实例写对方的节点：禁止。
struct Victim {
    slot: Rc<Cell<Option<Element>>>,
}

impl Component for Victim {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let inner = cx.create_child(root, NodeData::Div);
        self.slot.set(Some(inner));
        root
    }
}

struct SiblingWriter {
    victim: Rc<Cell<Option<Element>>>,
}

impl Component for SiblingWriter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let victim = self.victim.get().expect("受害者节点已就绪");
        cx.set_layout(victim, LayoutStyle::default());
        root
    }
}

struct SiblingHost {
    victim: Rc<Cell<Option<Element>>>,
}

impl Component for SiblingHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.mount(
            root,
            Victim {
                slot: Rc::clone(&self.victim),
            },
        );
        cx.mount(
            root,
            SiblingWriter {
                victim: Rc::clone(&self.victim),
            },
        );
        root
    }
}

#[test]
#[should_panic(expected = "只能写自己逻辑子树内的节点")]
fn sibling_may_not_write_other_instance() {
    let mut runtime = Runtime::new(200, 120);
    runtime.mount(SiblingHost {
        victim: Rc::new(Cell::new(None)),
    });
}

/// 子实例写父实例的节点：禁止。
struct UpWriter {
    target: Option<Element>,
}

impl Component for UpWriter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.set_layout(self.target.expect("父节点已传入"), LayoutStyle::default());
        root
    }
}

struct UpHost;

impl Component for UpHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.mount(root, UpWriter { target: Some(root) });
        root
    }
}

#[test]
#[should_panic(expected = "只能写自己逻辑子树内的节点")]
fn child_may_not_write_ancestor_nodes() {
    let mut runtime = Runtime::new(200, 120);
    runtime.mount(UpHost);
}
