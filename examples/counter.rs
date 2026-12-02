//! 最小纯代码 Counter：一个 `Component`、一个文本、三个按钮。
//!
//! `build` 只跑一次；点击时 `command` 经 `Ctx` 直接改文本节点。
//! 对照 `xml_counter.rs`：同样界面用 XML + ViewModel 只需写数据和方法。
//!
//! 运行：`cargo run --example counter`（需要图形环境）。

use std::error::Error;

use weaveui::dom::{AlignItems, Element, FlexDirection, FontSpec, JustifyContent, RawCommand};
use weaveui::geom::{Edges, Size};
use weaveui::platform::{WindowOptions, run};
use weaveui::runtime::Runtime;
use weaveui::widget::{Button, Component, Ctx, Row, Text};

#[derive(Default)]
struct Counter {
    root: Element,
    label: Element,
    inc: Option<Button>,
    dec: Option<Button>,
    reset: Option<Button>,
    count: i64,
}

impl Component for Counter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.div();
        cx.edit_layout(self.root, |layout| {
            layout.fill_viewport = true;
            layout.padding = Edges::all(24.0);
            layout.direction = FlexDirection::Column;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Center;
            layout.gap = Size::new(0.0, 16.0);
        });
        self.label = Text::build(
            cx,
            self.root,
            "0",
            FontSpec {
                size: 32.0,
                weight: 600,
                ..FontSpec::default()
            },
        )
        .root;

        let buttons = Row::build(cx, self.root, 0.0).with_gap(cx, 8.0);
        self.dec = Some(Button::build(cx, buttons.root, "−1"));
        self.reset = Some(Button::build(cx, buttons.root, "Reset"));
        self.inc = Some(Button::build(cx, buttons.root, "+1"));
        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if self.inc.as_ref().is_some_and(|button| *key == button.handle(cx).root) {
            self.count += 1;
        } else if self.dec.as_ref().is_some_and(|button| *key == button.handle(cx).root) {
            self.count -= 1;
        } else if self.reset.as_ref().is_some_and(|button| *key == button.handle(cx).root) {
            self.count = 0;
        } else {
            return false;
        }
        cx.set_text(self.label, self.count.to_string());
        true
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    run(
        |runtime: &mut Runtime| {
            runtime.mount(Counter::default());
        },
        WindowOptions::new("weaveui · Counter（纯代码）").size(360, 220),
    )?;
    Ok(())
}
