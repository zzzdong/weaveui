//! Table — 基础表格。
//!
//! MVP：header row + 数据行 + 偶数行条纹。

use std::collections::HashMap;

use crate::dom::{AlignItems, Cursor, Element, FlexDirection, JustifyContent, Length, NodeData, PointerEvents};
use crate::geom::{Corners, Edges};
use crate::widget::controls::util::font_spec;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, RadiusToken, TextToken};

/// 列定义。
#[derive(Debug, Clone)]
pub struct TableColumn {
    pub key: String,
    pub title: String,
    pub width: f64,
}

/// 行数据：key → value。
pub type TableRowData = HashMap<String, String>;

#[derive(Debug, Clone)]
pub struct Table {
    pub root: Element,
}

impl Table {
    pub fn build(cx: &mut Ctx<'_>, parent: Element, columns: Vec<TableColumn>, rows: Vec<TableRowData>) -> Self {
        let _handle = cx.mount_control(parent, TableWidget::new(columns, rows));
        Self { root: _handle.root }
    }
}

pub(crate) struct TableWidget {
    root: Element,
    columns: Vec<TableColumn>,
    rows: Vec<TableRowData>,
    /// 已渲染的所有子节点（header row + data rows）。
    rendered: Vec<Element>,
}

impl TableWidget {
    fn new(columns: Vec<TableColumn>, rows: Vec<TableRowData>) -> Self {
        Self {
            root: Element::default(),
            columns,
            rows,
            rendered: Vec::new(),
        }
    }

    fn clear(&mut self, cx: &mut Ctx<'_>) {
        for node in self.rendered.drain(..) {
            cx.remove(node);
        }
    }

    fn render(&mut self, cx: &mut Ctx<'_>) {
        let theme = cx.theme_shared();
        let header_font = font_spec(theme.font(FontToken::BodyMedium));
        let row_font = font_spec(theme.font(FontToken::BodySmall));

        // Header row
        let header_row = cx.create(NodeData::Div);
        cx.edit_layout(header_row, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.justify_content = JustifyContent::Start;
            layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
        });
        cx.edit_visual(header_row, |visual| {
            visual.background = theme.bg(BgToken::SecondaryContainer);
            visual.border_color = theme.border(BorderToken::Level2);
        });
        for col in &self.columns {
            let cell = cx.create_child(
                header_row,
                NodeData::Text {
                    content: col.title.clone().into(),
                    font: header_font.clone(),
                },
            );
            cx.edit_layout(cell, |layout| {
                layout.padding = Edges::new(8.0, 12.0, 8.0, 12.0);
                layout.width = Length::px(col.width);
            });
            cx.edit_visual(cell, |visual| visual.color = theme.text(TextToken::Primary));
        }
        cx.append(self.root, header_row);
        self.rendered.push(header_row);

        // 数据行
        for (i, row) in self.rows.iter().enumerate() {
            let row_node = cx.create(NodeData::Div);
            let is_even = i % 2 == 0;
            cx.edit_layout(row_node, |layout| {
                layout.direction = FlexDirection::Row;
                layout.align_items = AlignItems::Center;
                layout.justify_content = JustifyContent::Start;
                layout.min_height = Length::px(40.0);
                layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
            });
            cx.edit_visual(row_node, |visual| {
                if is_even {
                    visual.background = theme.bg(BgToken::Container);
                }
                visual.border_color = theme.border(BorderToken::Level2);
                visual.corner_radius = Corners::all(0.0);
                visual.cursor = Cursor::Pointer;
                visual.pointer_events = PointerEvents::Auto;
            });

            for col in &self.columns {
                let text = row.get(&col.key).cloned().unwrap_or_default();
                let cell = cx.create_child(
                    row_node,
                    NodeData::Text {
                        content: text.into(),
                        font: row_font.clone(),
                    },
                );
                cx.edit_layout(cell, |layout| {
                    layout.padding = Edges::new(8.0, 12.0, 8.0, 12.0);
                    layout.width = Length::px(col.width);
                });
                cx.edit_visual(cell, |visual| visual.color = theme.text(TextToken::Primary));
            }

            cx.append(self.root, row_node);
            self.rendered.push(row_node);
        }
    }
}

impl Widget for TableWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Column;
            layout.align_items = AlignItems::Stretch;
            layout.justify_content = JustifyContent::Start;
            layout.border = Edges::all(1.0);
            layout.min_width = Length::px(200.0);
        });
        cx.edit_visual(root, |visual| {
            visual.background = theme.bg(BgToken::Container);
            visual.border_color = theme.border(BorderToken::Level2);
            visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        });

        self.root = root;
        self.render(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        // 主题重建时重绘
        self.clear(cx);
        self.render(cx);
    }
}
