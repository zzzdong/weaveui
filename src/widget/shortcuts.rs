//! 组件级便捷构造与样式补丁：把「建节点 + 设样式」的样板收在一处。
//!
//! 这些方法只是 `Ctx` 的语法糖，不引入第二套真源：全部落到 `create` / `create_child` /
//! `set_layout` / `set_visual`，失效仍由 `Dom` 在写入点上报。
//!
//! 为什么要「补丁」而不是整份写入：后者会抹掉节点已有的视觉字段
//! （背景、圆角、文字色）。`edit_layout` / `edit_visual` 先取当前值再改，是唯一安全的
//! 局部写法。

use std::sync::Arc;

use crate::dom::{Element, FontSpec, Kind, LayoutStyle, NodeData, VisualStyle};
use crate::geom::{Rect, Size};

use super::controls::{Button, Center, Column, Divider, Progress, Row, Tag, Text};
use super::ctx::Ctx;
use super::theme::ControlTone;

impl Ctx<'_> {
    /// 新建一个**未挂载**的容器节点（组件根）。
    pub fn div(&mut self) -> Element {
        self.create(NodeData::Div)
    }

    /// 在 `parent` 下新建一个容器节点。
    pub fn div_in(&mut self, parent: Element) -> Element {
        self.create_child(parent, NodeData::Div)
    }

    /// 纵向容器。
    pub fn column(&mut self, parent: Element, gap: f64) -> Column {
        Column::build(self, parent, gap)
    }

    /// 横向容器。
    pub fn row(&mut self, parent: Element, gap: f64) -> Row {
        Row::build(self, parent, gap)
    }

    /// 居中容器。
    pub fn center(&mut self, parent: Element) -> Center {
        Center::build(self, parent)
    }

    /// 一段文本（默认正文字体）。
    pub fn text(&mut self, parent: Element, content: impl Into<Arc<str>>) -> Text {
        Text::build(self, parent, content, FontSpec::default())
    }

    /// 一段指定字体的文本。
    pub fn text_with(&mut self, parent: Element, content: impl Into<Arc<str>>, font: FontSpec) -> Text {
        Text::build(self, parent, content, font)
    }

    /// 按钮。
    pub fn button(&mut self, parent: Element, label: impl Into<Arc<str>>) -> Button {
        Button::build(self, parent, label)
    }

    /// 标签。
    pub fn tag(&mut self, parent: Element, text: &str, tone: ControlTone) -> Tag {
        Tag::build(self, parent, text, tone)
    }

    /// 分割线。
    pub fn divider(&mut self, parent: Element) -> Divider {
        Divider::build(self, parent)
    }

    /// 进度条（`ratio` 会被控件夹到 `0..=1`）。
    pub fn progress(&mut self, parent: Element, ratio: f64) -> Progress {
        Progress::build(self, parent, ratio)
    }

    /// 只改布局字段，其余样式保持原值。
    pub fn edit_layout(&mut self, node: Element, edit: impl FnOnce(&mut LayoutStyle)) {
        let Some(mut layout) = self.node(node).map(|current| *current.layout_style()) else {
            return;
        };
        edit(&mut layout);
        self.set_layout(node, layout);
    }

    /// 只改视觉字段，其余样式保持原值。
    pub fn edit_visual(&mut self, node: Element, edit: impl FnOnce(&mut VisualStyle)) {
        let Some(mut visual) = self.node(node).map(|current| current.visual().clone()) else {
            return;
        };
        edit(&mut visual);
        self.set_visual(node, visual.clone());
    }

    /// 节点的布局盒（世界坐标）。
    #[must_use]
    pub fn bounds(&self, node: Element) -> Option<Rect> {
        self.node(node).map(|current| current.layout().bounds())
    }

    /// 节点原语种类。
    #[must_use]
    pub fn kind(&self, node: Element) -> Option<Kind> {
        self.node(node).map(|current| current.data().kind())
    }

    /// 两轴同值的 `Size`（gap 便捷写法）。
    #[must_use]
    pub fn square(value: f64) -> Size {
        Size::new(value, value)
    }
}
