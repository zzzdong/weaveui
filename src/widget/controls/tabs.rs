//! `tabs` 控件：对齐 TDesign `<t-tabs>` 的 normal / tag 两种排布。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, AlignSelf, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, item_list, usize_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken, UiTheme,
};

/// TDesign `theme` 对应的两种页签排布。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabsTheme {
    /// 默认：标签等宽平分整行，选中项画品牌色指示条。
    #[default]
    Normal,
    /// 标签式：按文案宽度排列，不拉伸。
    Tag,
}

/// 选项卡状态：选中项、排布方式、悬停项。
#[derive(Debug, Clone, Copy)]
pub(crate) struct TabsState {
    selected: usize,
    theme: TabsTheme,
    hovered: Option<Element>,
}

/// 选项卡值句柄。
#[derive(Debug, Clone)]
pub struct Tabs {
    /// 根节点。
    pub root: Element,
    rows: Vec<(Element, Element, Element)>,
    state: Rc<Cell<TabsState>>,
}

super::util::impl_widget_handle!(Tabs);

pub(crate) struct TabsWidget {
    root: Element,
    labels: Vec<Arc<str>>,
    rows: Vec<(Element, Element, Element)>,
    state: Rc<Cell<TabsState>>,
}

impl Tabs {
    /// 从 XML 属性创建选项卡。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let labels = item_list(attrs);
        let labels_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let selected = usize_attr(attrs, "selected", 0);
        Self::build(cx, parent, &labels_refs, selected, TabsTheme::Normal)
    }

    /// 在父节点下建一行选项卡（`selected` 越界落到最后一项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str], selected: usize, theme: TabsTheme) -> Self {
        let labels: Vec<Arc<str>> = labels.iter().map(|label| Arc::from(*label)).collect();
        let state = Rc::new(Cell::new(TabsState {
            selected,
            theme,
            hovered: None,
        }));
        let handle = cx.mount_control(parent, TabsWidget::new(labels, Rc::clone(&state)));
        let rows = tab_rows(cx, handle.root);
        let mut value = state.get();
        value.selected = value.selected.min(rows.len().saturating_sub(1));
        value.theme = theme;
        state.set(value);
        TabsWidget::render(cx, &rows, value);
        Self {
            root: handle.root,
            rows,
            state,
        }
    }

    /// 当前排布方式。
    #[must_use]
    pub fn theme(&self) -> TabsTheme {
        self.state.get().theme
    }

    /// 某一项的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.rows.get(index).map(|(tab, _, _)| *tab)
    }

    /// 命中哪一项（命中标签文字时也算该页）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.rows
            .iter()
            .position(|(tab, label, _)| *tab == node || *label == node)
    }

    /// 切换排布方式（normal 等宽 / tag 按内容）。
    pub fn set_theme(&self, cx: &mut Ctx<'_>, theme: TabsTheme) {
        let mut state = self.state.get();
        if state.theme == theme {
            return;
        }
        state.theme = theme;
        self.state.set(state);
        TabsWidget::render(cx, &self.rows, state);
    }

    /// 设置整行宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.root, |layout| layout.width = Length::px(width));
    }

    /// 选中某一项：换文字色与指示条。
    pub fn select(&self, cx: &mut Ctx<'_>, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        let mut state = self.state.get();
        state.selected = index;
        self.state.set(state);
        TabsWidget::render(cx, &self.rows, state);
    }
}

/// 每个页签的子节点固定为「文本 + 指示条」。
fn tab_rows(cx: &Ctx<'_>, root: Element) -> Vec<(Element, Element, Element)> {
    let Some(node) = cx.node(root) else {
        return Vec::new();
    };
    node.child_nodes()
        .iter()
        .filter_map(|tab| {
            let children = cx.node(*tab)?.child_nodes();
            Some((*tab, *children.first()?, *children.get(1)?))
        })
        .collect()
}

impl TabsWidget {
    fn new(labels: Vec<Arc<str>>, state: Rc<Cell<TabsState>>) -> Self {
        Self {
            root: Element::default(),
            labels,
            rows: Vec::new(),
            state,
        }
    }

    fn render(cx: &mut Ctx<'_>, rows: &[(Element, Element, Element)], state: TabsState) {
        let tokens = cx.theme_shared();
        for (position, (tab, _, indicator)) in rows.iter().enumerate() {
            let active = position == state.selected;
            let hovered = state.hovered == Some(*tab);
            let parts = tab_style(&tokens, state.theme, active, hovered);
            cx.edit_layout(*tab, |layout| *layout = parts.layout);
            cx.edit_visual(*tab, |visual| *visual = parts.visual);
            let parts = indicator_style(&tokens, active);
            cx.edit_layout(*indicator, |layout| *layout = parts.layout);
            cx.edit_visual(*indicator, |visual| *visual = parts.visual);
        }
    }
}

impl Widget for TabsWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let tokens = cx.theme_shared();
        let root = cx.create(NodeData::Div);
        let mut root_layout = LayoutStyle::default();
        let mut root_visual = VisualStyle::default();
        root_layout.direction = FlexDirection::Row;
        root_layout.height = Length::px(tokens.px(SizeToken::Comp(ControlHeight::Xxl)));
        root_layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
        root_visual.border_color = tokens.border(BorderToken::Level1);
        root_visual.background = tokens.bg(BgToken::Container);
        cx.set_layout(root, root_layout);
        cx.set_visual(root, root_visual);

        for label in &self.labels {
            let tab = cx.create_child(root, NodeData::Div);
            let parts = tab_style(&tokens, self.state.get().theme, false, false);
            cx.set_layout(tab, parts.layout);
            cx.set_visual(tab, parts.visual);

            let mut label_visual = VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label_node = cx.create_child(
                tab,
                NodeData::Text {
                    content: Arc::clone(label),
                    font: font_spec(tokens.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label_node, LayoutStyle::default());
            cx.set_visual(label_node, label_visual);

            let indicator = cx.create_child(tab, NodeData::Div);
            let parts = indicator_style(&tokens, false);
            cx.set_layout(indicator, parts.layout);
            cx.set_visual(indicator, parts.visual);
            self.rows.push((tab, label_node, indicator));
        }
        self.root = root;
        let state = self.state.get();
        Self::render(cx, &self.rows, state);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self
                .rows
                .iter()
                .find(|(tab, label, _)| *tab == event.target || *label == event.target)
                .map(|(tab, _, _)| *tab),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        let mut state = self.state.get();
        if state.hovered != next {
            state.hovered = next;
            self.state.set(state);
            Self::render(cx, &self.rows, state);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        Self::render(cx, &self.rows, self.state.get());
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Tabs {
    fn kind(&self) -> &'static str {
        "<Tabs>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64) {
        self.select(cx, value as usize);
    }
    fn index_of(&self, node: Element) -> Option<usize> {
        Tabs::index_of(self, node)
    }
    fn row_node(&self, index: usize) -> Option<Element> {
        self.row_root(index)
    }
    fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>) {
        match index {
            Some(i) => self.select(cx, i),
            None => panic!("<Tabs> 没有空选中状态，`choose` 需要具体下标"),
        }
    }
}

fn tab_style(theme: &UiTheme, mode: TabsTheme, active: bool, hovered: bool) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.direction = FlexDirection::Column;
    layout.justify_content = JustifyContent::Center;
    layout.align_items = AlignItems::Center;
    layout.flex_grow = if mode == TabsTheme::Normal { 1.0 } else { 0.0 };
    layout.flex_shrink = if mode == TabsTheme::Tag { 0.0 } else { 1.0 };
    layout.padding = Edges::new(0.0, theme.px(SizeToken::PaddingLr(PaddingLr::S)), 0.0, 0.0);
    visual.cursor = Cursor::Pointer;
    visual.background = if hovered && !active {
        theme.bg(BgToken::ContainerHover)
    } else {
        Color::TRANSPARENT
    };
    visual.color = if active {
        theme.brand(Shade::Base)
    } else {
        theme.text(TextToken::Secondary)
    };
    Style { layout, visual }
}

fn indicator_style(theme: &UiTheme, active: bool) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.height = Length::px(3.0);
    layout.align_self = AlignSelf::Stretch;
    layout.margin.top = 2.0;
    visual.corner_radius = Corners::all(theme.radius(RadiusToken::Small));
    visual.background = if active {
        theme.brand(Shade::Base)
    } else {
        Color::TRANSPARENT
    };
    // 两个状态都开过渡，切换时 old/new transition 都 > 0 才触发；
    // 静止帧两个 indicator 的 background 都没变 → should_transition 永远不触发，零开销。
    visual.transition_duration = 0.2;
    Style { layout, visual }
}
