//! `widget_*` 集成测试共享的夹具与查询小工具。
//!
//! 每个测试文件都是独立的测试 crate；跨文件复用的组件与只读查询必须放在这里。
//! `#![allow(dead_code)]`：拆分后并非每个文件都会用到每一项。

#![allow(dead_code)]

use weaveui::dom::{Dom, Element, FontSpec, LayoutStyle, NodeData, PrimitiveState, RawCommand, VisualStyle};
use weaveui::runtime::Runtime;
use weaveui::widget::{Button, Component, Ctx, Input, Text};

#[derive(Default)]
pub struct Counter {
    pub count: usize,
    pub title: Element,
    pub button: Element,
}

impl Component for Counter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(8.0);
        layout.width = weaveui::dom::Length::px(160.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.title = Text::build(cx, root, "0", FontSpec::default()).root;
        self.button = Button::build(cx, root, "点我").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if *key != self.button {
            return false;
        }
        self.count += 1;
        cx.set_text(self.title, self.count.to_string());
        true
    }
}

#[derive(Default)]
pub struct Form {
    pub field: Element,
    pub echo: Element,
    pub button: Element,
}

impl Component for Form {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = weaveui::dom::FlexDirection::Column;
        layout.padding = weaveui::geom::Edges::all(8.0);
        layout.width = weaveui::dom::Length::px(220.0);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual);
        self.field = Input::build(cx, root, "名字").root;
        self.echo = Text::build(cx, root, "", FontSpec::default()).root;
        self.button = Button::build(cx, root, "确定").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if *key != self.button {
            return false;
        }
        let value = cx.value(self.field).unwrap_or_default();
        cx.set_text(self.echo, format!("你好，{value}"));
        true
    }
}

pub fn input_value(store: &Dom, node: Element) -> Option<String> {
    match &store.get(node)?.state().primitive {
        PrimitiveState::TextInput(input) => Some(input.value()),
        _ => None,
    }
}

/// 终端式被动捕获面：只接键、不自绘文本；用于验证旁路按键与剪贴板通道。
#[derive(Default)]
pub struct Viewer {
    pub capture: Element,
    /// 收到的按键名（`RawCommand::Key`）。
    pub keys: Vec<String>,
}

impl Component for Viewer {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let layout = LayoutStyle {
            width: weaveui::dom::Length::px(200.0),
            height: weaveui::dom::Length::px(120.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(root, layout);
        self.capture = cx.create_child(
            root,
            NodeData::TextInput {
                initial: "".into(),
                placeholder: "".into(),
                font: FontSpec::default(),
                multiline: false,
                secure: false,
                placeholder_color: None,
                selection_color: None,
                passive: true,
                ime: false,
                context_menu: false,
            },
        );
        cx.set_layout(
            self.capture,
            LayoutStyle {
                position: weaveui::dom::PositionType::Absolute,
                inset: weaveui::geom::Edges::all(0.0),
                ..LayoutStyle::default()
            },
        );
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Key { name, ctrl, shift, .. } = command else {
            return false;
        };
        self.keys.push(name.to_string());
        if *ctrl && *shift && name.eq_ignore_ascii_case("c") {
            cx.set_clipboard("选中文本");
            return true;
        }
        true
    }
}

pub fn number_value(runtime: &Runtime, input: Element) -> f64 {
    input_value(runtime.store(), input)
        .and_then(|text| text.trim().parse().ok())
        .expect("数字输入框文本可解析")
}

pub fn find_text(store: &Dom, root: Element) -> Option<String> {
    let node = store.get(root)?;
    if let NodeData::Text { content, .. } = node.data() {
        return Some(content.to_string());
    }
    store.children(root).iter().find_map(|child| find_text(store, *child))
}
