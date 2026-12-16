//! Table — 基础表格。
//!
//! MVP：header row + 数据行 + 偶数行条纹。VM 绑定：`rows="{字段}"` / `columns="{字段}"`。

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::dom::{AlignItems, Cursor, Element, FlexDirection, JustifyContent, Length, NodeData, PointerEvents};
use crate::geom::{Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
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

#[derive(Debug, Clone, Default)]
struct TableState {
    columns: Vec<TableColumn>,
    rows: Vec<TableRowData>,
    /// 每次 set_rows / set_data 递增，TableWidget 的 tick 据此检测数据变化并重绘。
    version: u64,
}

/// 表格句柄。通过共享状态跨帧更新数据。
#[derive(Debug, Clone)]
pub struct Table {
    pub root: Element,
    state: Rc<RefCell<TableState>>,
}

impl Table {
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, _attrs: &Attrs) -> Self {
        let cols = vec![
            TableColumn {
                key: "name".into(),
                title: "名称".into(),
                width: 120.0,
            },
            TableColumn {
                key: "value".into(),
                title: "值".into(),
                width: 120.0,
            },
        ];
        let rows: Vec<TableRowData> = vec![HashMap::from([
            ("name".to_string(), "项目".to_string()),
            ("value".to_string(), "001".to_string()),
        ])];
        Self::build(cx, parent, cols, rows)
    }

    pub fn build(cx: &mut Ctx<'_>, parent: Element, columns: Vec<TableColumn>, rows: Vec<TableRowData>) -> Self {
        let state = Rc::new(RefCell::new(TableState {
            columns,
            rows,
            version: 0,
        }));
        let _handle = cx.mount_control(parent, TableWidget::new(Rc::clone(&state)));
        Self {
            root: _handle.root,
            state,
        }
    }

    /// 换整份数据（columns + rows），重绘所有行。
    ///
    /// 这里只更新共享 state 并递增版本；实际 DOM 重建由 TableWidget 在自己的
    /// `tick` 里完成（它是行节点的 owner，自己删自己重建，不触犯 owner 约定）。
    pub fn set_data(&self, cx: &mut Ctx<'_>, columns: Vec<TableColumn>, rows: Vec<TableRowData>) {
        let mut state = self.state.borrow_mut();
        *state = TableState {
            columns,
            rows,
            version: state.version.wrapping_add(1),
        };
        drop(state);
        let _ = cx; // 本次不直接操作 DOM，留给 TableWidget 的 tick
    }

    /// 只换行数据（列定义保持不变）。
    pub fn set_rows(&self, cx: &mut Ctx<'_>, rows: Vec<TableRowData>) {
        let mut state = self.state.borrow_mut();
        state.rows = rows;
        state.version = state.version.wrapping_add(1);
        drop(state);
        let _ = cx;
    }
}

pub(crate) struct TableWidget {
    root: Element,
    state: Rc<RefCell<TableState>>,
    rendered: Vec<Element>,
    last_version: u64,
}

impl TableWidget {
    fn new(state: Rc<RefCell<TableState>>) -> Self {
        Self {
            root: Element::default(),
            state,
            rendered: Vec::new(),
            last_version: 0,
        }
    }

    fn clear(&mut self, cx: &mut Ctx<'_>) {
        // 由 TableWidget 自己删自己 render_from 创建的节点（owner = self），
        // 不触犯宿主的写入权，也不会触发 owner 级联。
        for node in self.rendered.drain(..) {
            cx.remove(node);
        }
    }

    fn render_from(&mut self, cx: &mut Ctx<'_>, columns: &[TableColumn], rows: &[TableRowData]) {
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
        for col in columns {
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
        for (i, row) in rows.iter().enumerate() {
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

            for col in columns {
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
        let state = self.state.borrow().clone();
        self.last_version = state.version;
        let TableState { columns, rows, .. } = state;
        self.render_from(cx, &columns, &rows);
        root
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        let current = self.state.borrow().version;
        if current == self.last_version {
            return;
        }
        self.clear(cx);
        let state = self.state.borrow().clone();
        self.last_version = state.version;
        let TableState { columns, rows, .. } = state;
        self.render_from(cx, &columns, &rows);
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        // 主题重建时重绘：同时刷 version 让 tick 不重复工作。
        self.clear(cx);
        let state = self.state.borrow().clone();
        self.last_version = state.version;
        let TableState { columns, rows, .. } = state;
        self.render_from(cx, &columns, &rows);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Table {
    fn kind(&self) -> &'static str {
        "<Table>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_rows(&mut self, cx: &mut Ctx<'_>, rows: Vec<TableRowData>) {
        Table::set_rows(self, cx, rows);
    }
}
