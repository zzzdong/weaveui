//! 最小纯代码 Counter：一个 `Component`、一个按钮、一个文本节点。
//!
//! `build` 只跑一次；点击时 `command` 经 `Ctx` 直接改文本节点。
//! 对照 `xml_counter.rs`：同样界面用 XML + ViewModel 只需写数据和方法。
//!
//! 运行：`cargo run --example counter`（需要图形环境）。

use std::error::Error;

use weaveui::dom::{Element, FontSpec, Length, RawCommand};
use weaveui::geom::{Edges, Size};
use weaveui::platform::{WindowOptions, run};
use weaveui::runtime::Runtime;
use weaveui::widget::{Button, Component, Ctx, Text};

#[derive(Default)]
struct Counter {
    root: Element,
    label: Element,
    inc: Option<Button>,
    count: i64,
}

impl Component for Counter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.div();
        cx.edit_layout(self.root, |layout| {
            layout.padding = Edges::all(24.0);
            layout.width = Length::px(200.0);
            layout.gap = Size::new(8.0, 8.0);
        });
        self.label = Text::build(cx, self.root, "0", FontSpec::default()).root;
        self.inc = Some(Button::build(cx, self.root, "+1"));
        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if self.inc.as_ref().is_none_or(|button| *key != button.root) {
            return false;
        }
        self.count += 1;
        cx.set_text(self.label, self.count.to_string());
        true
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    run(
        |runtime: &mut Runtime| {
            runtime.mount(Counter::default());
        },
        WindowOptions::new("weaveui · Counter（纯代码）").size(280, 160),
    )?;
    Ok(())
}
