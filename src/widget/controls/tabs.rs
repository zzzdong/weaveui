//! `tabs` 控件：对齐 TDesign `<t-tabs>` 的 normal / tag 两种排布。

use std::any::Any;
use std::sync::Arc;

use super::util::font_spec;
use crate::dom::{
    AlignItems, AlignSelf, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle, WidgetId,
};
use crate::geom::{Color, Corners, Edges};
use crate::widget::ctx::{Ctx, StyleMsg, Widget};
use crate::widget::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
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

/// 选项卡值句柄。
#[derive(Debug, Clone)]
pub struct Tabs {
    id: WidgetId,
    /// 根节点。
    pub root: Element,
    tabs: Vec<(Element, Element)>,
    theme: TabsTheme,
}

struct TabRow {
    tab: Element,
    label: Element,
    indicator: Element,
}

enum TabsMsg {
    Select(usize),
    Theme(TabsTheme),
    Width(f64),
}

pub(crate) struct TabsWidget {
    root: Element,
    labels: Vec<Arc<str>>,
    tabs: Vec<TabRow>,
    selected: usize,
    theme: TabsTheme,
    hovered: Option<Element>,
}

impl Tabs {
    /// 在父节点下建一行选项卡（`selected` 越界落到最后一项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str], selected: usize, theme: TabsTheme) -> Self {
        let labels: Vec<Arc<str>> = labels.iter().map(|label| Arc::from(*label)).collect();
        let handle = cx.mount_control(parent, TabsWidget::new(labels, selected, theme));
        Self {
            id: handle.id,
            root: handle.root,
            tabs: tab_rows(cx, handle.root),
            theme,
        }
    }

    /// 当前排布方式。
    #[must_use]
    pub const fn theme(&self) -> TabsTheme {
        self.theme
    }

    /// 某一项的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.tabs.get(index).map(|(tab, _)| *tab)
    }

    /// 命中哪一项（命中标签文字时也算该页）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.tabs.iter().position(|(tab, label)| *tab == node || *label == node)
    }

    /// 切换排布方式（normal 等宽 / tag 按内容）。
    pub fn set_theme(&self, cx: &mut Ctx<'_>, theme: TabsTheme) {
        cx.tell(self.id, TabsMsg::Theme(theme));
    }

    /// 设置整行宽度。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.tell(self.id, TabsMsg::Width(width));
    }

    /// 选中某一项：换文字色与指示条。
    pub fn select(&self, cx: &mut Ctx<'_>, index: usize) {
        cx.tell(self.id, TabsMsg::Select(index));
    }
}

/// 每个页签的子节点固定为「文本 + 指示条」。
fn tab_rows(cx: &Ctx<'_>, root: Element) -> Vec<(Element, Element)> {
    let Some(node) = cx.node(root) else {
        return Vec::new();
    };
    node.child_nodes()
        .iter()
        .filter_map(|tab| {
            let children = cx.node(*tab)?.child_nodes();
            Some((*tab, *children.first()?))
        })
        .collect()
}

impl TabsWidget {
    fn new(labels: Vec<Arc<str>>, selected: usize, theme: TabsTheme) -> Self {
        Self {
            root: Element::default(),
            labels,
            tabs: Vec::new(),
            selected,
            theme,
            hovered: None,
        }
    }

    fn select(&mut self, cx: &mut Ctx<'_>, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.selected = index;
        self.apply_tabs(cx);
    }

    fn apply_tabs(&self, cx: &mut Ctx<'_>) {
        let tokens = cx.theme_shared();
        for (position, row) in self.tabs.iter().enumerate() {
            let active = position == self.selected;
            let hovered = self.hovered == Some(row.tab);
            let parts = tab_style(&tokens, self.theme, active, hovered);
            cx.set_layout(row.tab, parts.layout);
            cx.set_visual(row.tab, parts.visual);
            let parts = indicator_style(&tokens, active);
            cx.set_layout(row.indicator, parts.layout);
            cx.set_visual(row.indicator, parts.visual);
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
            let parts = tab_style(&tokens, self.theme, false, false);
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
            self.tabs.push(TabRow {
                tab,
                label: label_node,
                indicator,
            });
        }
        self.root = root;
        self.selected = self.selected.min(self.tabs.len().saturating_sub(1));
        self.apply_tabs(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self
                .tabs
                .iter()
                .find(|row| row.tab == event.target || row.label == event.target)
                .map(|row| row.tab),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next != self.hovered {
            self.hovered = next;
            self.apply_tabs(cx);
        }
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_tabs(cx);
    }

    fn apply_msg(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool {
        if let Some(style) = msg.downcast_ref::<StyleMsg>() {
            cx.set_layout(self.root, style.layout);
            cx.set_visual(self.root, style.visual.clone());
            return true;
        }
        let Some(msg) = msg.downcast_ref::<TabsMsg>() else {
            return false;
        };
        match msg {
            TabsMsg::Select(index) => self.select(cx, *index),
            TabsMsg::Theme(theme) => {
                self.theme = *theme;
                self.apply_tabs(cx);
            }
            TabsMsg::Width(width) => cx.edit_layout(self.root, |layout| {
                layout.width = Length::px(*width);
            }),
        }
        true
    }
}

fn tab_style(theme: &crate::widget::theme::UiTheme, mode: TabsTheme, active: bool, hovered: bool) -> Style {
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

fn indicator_style(theme: &crate::widget::theme::UiTheme, active: bool) -> Style {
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
    Style { layout, visual }
}
