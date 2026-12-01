//! 保留式 DOM 的端到端示例：Component 直接持 `Element` 写 DOM。
//!
//! `build` 只跑一次，之后所有变化都由 Component 在命令里直接写节点；
//! 子 Component 用 `Ctx::mount` 内嵌，并可用 `post_to_parent` 通知父级。
//!
//! 运行：`cargo run --example widget_demo`（需要图形环境）。

use std::error::Error;

use weaveui::dom::{Element, FlexDirection, FontSpec, Length, RawCommand};
use weaveui::geom::{Edges, Size};
use weaveui::platform::{WindowOptions, run};
use weaveui::runtime::Runtime;
use weaveui::widget::ControlTone;
use weaveui::widget::{
    Button, Checkbox, Component, Ctx, Divider, InputNumber, Loading, MenuItem, MenuItemAction, Message, Progress, Row,
    Select, Slider, Switch, Tabs, TabsTheme, Tag, Text, WidgetHandle,
};

const TABS: [&str; 3] = ["计数器", "表单", "其它"];
const OPTIONS: [&str; 3] = ["甲", "乙", "丙"];
const MENU_ITEMS: [&str; 3] = ["重置计数", "复制", "粘贴"];

#[derive(Default)]
struct NestedCounter {
    root: Element,
    button: Option<Button>,
    label: Element,
    count: usize,
}

impl Component for NestedCounter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.root = cx.div();
        cx.edit_layout(self.root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.width = Length::px(180.0);
            layout.gap = Size::new(8.0, 0.0);
        });
        self.button = Some(Button::build(cx, self.root, "内嵌 +1"));
        self.label = Text::build(cx, self.root, "0", FontSpec::default()).root;
        self.root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Click { key: Some(key), .. } = command else {
            return false;
        };
        if self.button.as_ref().is_none_or(|button| *key != button.root) {
            return false;
        }
        self.count += 1;
        cx.set_text(self.label, self.count.to_string());
        cx.post_to_parent(RawCommand::TextChanged {
            target: cx.widget_id(),
            key: self.root,
            value: format!("点击 {}", self.count).into(),
        });
        true
    }
}

#[derive(Default)]
struct Demo {
    tabs: Option<Tabs>,
    tab_status: Element,
    count_button: Option<Button>,
    count_label: Element,
    count: usize,
    nested: Option<WidgetHandle>,
    nested_status: Element,
    number: Option<InputNumber>,
    select: Option<Select>,
    select_status: Element,
    menu: Option<MenuItem>,
    menu_status: Element,
    slider: Option<Slider>,
    progress: Option<Progress>,
    check: Option<Checkbox>,
    checked: bool,
    switch: Option<Switch>,
    switched: bool,
    loading: Option<Loading>,
    toast_button: Option<Button>,
    toast: Option<Message>,
}

impl Component for Demo {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.div();
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.padding = Edges::all(20.0);
            layout.width = Length::px(400.0);
            layout.gap = Size::new(12.0, 12.0);
        });

        let title_font = FontSpec {
            size: 20.0,
            weight: 600,
            ..FontSpec::default()
        };
        Text::build(cx, root, "widget DOM demo", title_font);
        Text::build(
            cx,
            root,
            "Component 直接持句柄写 DOM：没有 ViewTree / Reconciler / key",
            FontSpec::default(),
        );
        Divider::build(cx, root);

        self.tabs = Some(Tabs::build(cx, root, &TABS, 0, TabsTheme::Normal));
        self.tab_status = Text::build(cx, root, "当前：计数器", FontSpec::default()).root;

        let counter_row = Row::build(cx, root, 0.0);
        self.count_button = Some(Button::build(cx, counter_row.root, "+1"));
        self.count_label = Text::build(cx, counter_row.root, "0", FontSpec::default()).root;

        let nested_row = Row::build(cx, root, 0.0);
        self.nested = Some(cx.mount(nested_row.root, NestedCounter::default()));
        self.nested_status = Text::build(cx, root, "内嵌 Component：等待点击", FontSpec::default()).root;

        self.number = Some(InputNumber::build(cx, root, 3.0, 0.0, 9.0, 1.0));

        self.select = Some(Select::build(cx, root, &OPTIONS, Some(0)));
        self.select_status = Text::build(cx, root, "选择：甲", FontSpec::default()).root;

        self.menu = Some(MenuItem::build(cx, root, "操作", &MENU_ITEMS));
        self.menu_status = Text::build(cx, root, "菜单：未选择", FontSpec::default()).root;

        self.slider = Some(Slider::build(cx, root, 0.0, 100.0, 20.0));
        self.progress = Some(Progress::build(cx, root, 0.2));

        self.checked = true;
        self.check = Some(Checkbox::build(cx, root, "启用提示", self.checked));
        self.switch = Some(Switch::build(cx, root, self.switched));
        Tag::build(cx, root, "widget", ControlTone::Primary);

        self.loading = Some(Loading::build(cx, root, "加载中"));
        self.toast_button = Some(Button::build(cx, root, "弹一条消息"));

        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        match command {
            RawCommand::Click { key: Some(key), .. } => {
                if self.count_button.as_ref().is_some_and(|button| *key == button.root) {
                    self.count += 1;
                    cx.set_text(self.count_label, self.count.to_string());
                    return true;
                }
                if self.toast_button.as_ref().is_some_and(|button| *key == button.root) {
                    if let Some(old) = self.toast.take() {
                        cx.unmount(old.handle());
                    }
                    self.toast = Some(Message::show(cx, "已保存", 2.0));
                    return true;
                }
                if let Some(number) = &mut self.number {
                    if number.is_inc(*key) {
                        number.step(cx, 1.0);
                        return true;
                    }
                    if number.is_dec(*key) {
                        number.step(cx, -1.0);
                        return true;
                    }
                }
                if let Some(tabs) = &mut self.tabs
                    && let Some(index) = tabs.index_of(*key)
                {
                    tabs.select(cx, index);
                    if let Some(label) = TABS.get(index) {
                        cx.set_text(self.tab_status, format!("当前：{label}"));
                    }
                    return true;
                }
                if let Some(select) = &self.select
                    && let Some(index) = select.option_at(*key)
                {
                    select.select(cx, index);
                    if let Some(value) = OPTIONS.get(index) {
                        cx.set_text(self.select_status, format!("选择：{value}"));
                    }
                    return true;
                }
                if let Some(check) = &self.check
                    && *key == check.root
                {
                    self.checked = !self.checked;
                    check.set_checked(cx, self.checked);
                    return true;
                }
                if let Some(switch) = &self.switch
                    && *key == switch.root
                {
                    self.switched = !self.switched;
                    switch.set_on(cx, self.switched);
                    return true;
                }
                false
            }
            RawCommand::SliderChanged { key, value, .. } => {
                if let Some(slider) = &self.slider
                    && *key == slider.root
                {
                    if let Some(progress) = &mut self.progress {
                        progress.set_value(cx, value / 100.0);
                    }
                    return true;
                }
                false
            }
            RawCommand::TextChanged { key, value, .. } => {
                if command.target() == cx.widget_id() && self.nested.is_some_and(|nested| nested.root == *key) {
                    cx.set_text(self.nested_status, format!("内嵌 Component 通知：{value}"));
                    return true;
                }
                if let Some(number) = &mut self.number
                    && number.is_input(command)
                {
                    number.commit(cx, value);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn on_child_action(
        &mut self,
        _from: weaveui::dom::WidgetId,
        action: &mut dyn std::any::Any,
        cx: &mut Ctx<'_>,
    ) -> bool {
        if action.downcast_ref::<weaveui::widget::MessageAction>().is_some() {
            if let Some(toast) = self.toast.take() {
                cx.unmount(toast.handle());
            }
            return true;
        }
        let Some(MenuItemAction::Selected(index)) = action.downcast_ref::<MenuItemAction>() else {
            return false;
        };
        let label = MENU_ITEMS.get(*index).copied().unwrap_or("?");
        cx.set_text(self.menu_status, format!("菜单：{label}"));
        true
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    run(
        |runtime: &mut Runtime| {
            runtime.mount(Demo::default());
        },
        WindowOptions::new("weaveui · widget DOM").size(460, 680),
    )?;
    Ok(())
}
