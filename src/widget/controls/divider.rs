//! `divider` 控件。

use std::cell::Cell;
use std::rc::Rc;

use crate::dom::{Element, Length, NodeData};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::BorderToken;

/// 一条分隔线（1 逻辑像素，撑满父宽）。
#[derive(Debug, Clone)]
pub struct Divider {
    id: crate::dom::WidgetId,
    /// 根节点。
    pub root: Element,
    state: Rc<Cell<DividerState>>,
}

super::util::impl_widget_handle!(Divider);

/// 控件状态：宽度；线段颜色只跟主题走。
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct DividerState {
    width: Option<f64>,
}

pub(crate) struct DividerWidget {
    root: Element,
    state: Rc<Cell<DividerState>>,
}

impl Divider {
    /// 在父节点下建一条分隔线。
    pub fn build(cx: &mut Ctx<'_>, parent: Element) -> Self {
        let state = Rc::new(Cell::new(DividerState::default()));
        let handle = cx.mount_control(parent, DividerWidget::new(Rc::clone(&state)));
        Self {
            id: handle.id,
            root: handle.root,
            state,
        }
    }

    /// 设置分隔线宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        let mut state = self.state.get();
        state.width = Some(width);
        self.state.set(state);
        cx.edit_layout(self.root, |layout| layout.width = Length::px(width));
    }

    /// 设置上外边距。
    pub fn set_margin_top(&self, cx: &mut Ctx<'_>, margin: f64) {
        cx.edit_layout(self.root, |layout| layout.margin.top = margin);
    }
}

impl DividerWidget {
    fn new(state: Rc<Cell<DividerState>>) -> Self {
        Self {
            root: Element::default(),
            state,
        }
    }

    fn render(cx: &mut Ctx<'_>, root: Element, state: DividerState) {
        cx.edit_layout(root, |layout| {
            layout.height = Length::px(1.0);
            if let Some(width) = state.width {
                layout.width = Length::px(width);
            }
        });
        let color = cx.theme().border(BorderToken::Level1);
        cx.edit_visual(root, |visual| visual.background = color);
    }
}

impl Widget for DividerWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.root = root;
        Self::render(cx, root, self.state.get());
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        Self::render(cx, self.root, self.state.get());
    }
}
