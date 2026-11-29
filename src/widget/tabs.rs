//! `tabs` 控件：对齐 TDesign `<t-tabs>` 的 normal / tag 两种排布。

use std::sync::Arc;

use super::ctx::Ctx;
use super::theme::{
    BgToken, BorderToken, ControlHeight, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken,
};
use super::util::font_spec;
use crate::dom::{
    AlignItems, AlignSelf, Cursor, Element, EventFlow, FlexDirection, JustifyContent, LayoutStyle, Length, NodeData,
    Style, TextVerticalAnchor, UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Color, Corners, Edges};

/// TDesign `theme` 对应的两种页签排布。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabsTheme {
    /// 默认：标签等宽平分整行，选中项画品牌色指示条。
    #[default]
    Normal,
    /// 标签式：按文案宽度排列，不拉伸。
    Tag,
}

/// 选项卡：一行标签 + 当前项指示条。
pub struct Tabs {
    /// 根节点。
    pub root: Element,
    tabs: Vec<TabRow>,
    selected: usize,
    theme: TabsTheme,
    hovered: Option<Element>,
}

struct TabRow {
    tab: Element,
    label: Element,
    indicator: Element,
}

impl Tabs {
    /// 在父节点下建一行选项卡（`selected` 越界落到最后一项）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, labels: &[&str], selected: usize, theme: TabsTheme) -> Self {
        let tokens = cx.theme_shared();
        let root = cx.create_child(parent, NodeData::Div);
        let mut root_layout = LayoutStyle::default();
        let mut root_visual = VisualStyle::default();
        root_layout.direction = FlexDirection::Row;
        root_layout.height = Length::px(tokens.px(SizeToken::Comp(ControlHeight::Xxl)));
        root_layout.border = Edges::new(0.0, 0.0, 1.0, 0.0);
        root_visual.border_color = tokens.border(BorderToken::Level1);
        root_visual.background = tokens.bg(BgToken::Container);
        cx.set_layout(root, root_layout);
        cx.set_visual(root, root_visual.clone());

        let mut tabs = Vec::with_capacity(labels.len());
        for label in labels {
            let tab = cx.create_child(root, NodeData::Div);
            {
                let parts = tab_style(&tokens, theme, false, false);
                cx.set_layout(tab, parts.layout);
                cx.set_visual(tab, parts.visual);
            }

            let label_layout = LayoutStyle::default();

            let mut label_visual = VisualStyle::default();
            label_visual.inherit_color = true;
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            let label_node = cx.create_child(
                tab,
                NodeData::Text {
                    content: Arc::from(*label),
                    font: font_spec(tokens.font(FontToken::BodyMedium)),
                },
            );
            cx.set_layout(label_node, label_layout);
            cx.set_visual(label_node, label_visual.clone());

            let indicator = cx.create_child(tab, NodeData::Div);
            {
                let parts = indicator_style(&tokens, false);
                cx.set_layout(indicator, parts.layout);
                cx.set_visual(indicator, parts.visual);
            }
            tabs.push(TabRow {
                tab,
                label: label_node,
                indicator,
            });
        }

        let mut bar = Self {
            root,
            tabs,
            selected: 0,
            theme,
            hovered: None,
        };
        let selected = selected.min(labels.len().saturating_sub(1));
        bar.select(cx, selected);
        bar
    }

    /// 当前选中项。
    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    /// 当前排布方式。
    #[must_use]
    pub const fn theme(&self) -> TabsTheme {
        self.theme
    }

    /// 是否选中该项。
    #[must_use]
    pub const fn is_selected(&self, index: usize) -> bool {
        self.selected == index
    }

    /// 某一项的根节点（锚定 / 测试用）。
    #[must_use]
    pub fn row_root(&self, index: usize) -> Option<Element> {
        self.tabs.get(index).map(|row| row.tab)
    }

    /// 命中哪一项（命中标签文字时也算该页）。
    #[must_use]
    pub fn index_of(&self, node: Element) -> Option<usize> {
        self.tabs.iter().position(|row| row.tab == node || row.label == node)
    }

    /// 切换排布方式（normal 等宽 / tag 按内容）。
    pub fn set_theme(&mut self, cx: &mut Ctx<'_>, theme: TabsTheme) {
        self.theme = theme;
        self.apply_tabs(cx);
    }

    /// 选中某一项：换文字色与指示条。
    pub fn select(&mut self, cx: &mut Ctx<'_>, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.selected = index;
        self.apply_tabs(cx);
        for (position, row) in self.tabs.iter().enumerate() {
            {
                let parts = indicator_style(cx.theme(), position == index);
                cx.set_layout(row.indicator, parts.layout);
                cx.set_visual(row.indicator, parts.visual);
            }
        }
    }

    /// 处理节点级指针事件。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        let next = match &event.kind {
            UiEventKind::PointerEnter { .. } => self.index_of(event.target).and_then(|index| self.row_root(index)),
            UiEventKind::PointerLeave { .. } => None,
            _ => return EventFlow::Pass,
        };
        if next == self.hovered {
            // 与本控件无关的进出（target 不在任何页签上）：放行给后面的控件。
            return if next.is_some() {
                EventFlow::Handled
            } else {
                EventFlow::Pass
            };
        }
        self.hovered = next;
        self.apply_tabs(cx);
        EventFlow::Handled
    }

    /// 从当前主题重建标签样式。
    pub fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_tabs(cx);
    }

    fn apply_tabs(&self, cx: &mut Ctx<'_>) {
        let tokens = cx.theme_shared();
        for (position, row) in self.tabs.iter().enumerate() {
            let active = position == self.selected;
            let hovered = self.hovered == Some(row.tab);
            {
                let parts = tab_style(&tokens, self.theme, active, hovered);
                cx.set_layout(row.tab, parts.layout);
                cx.set_visual(row.tab, parts.visual);
            }
            {
                let parts = indicator_style(&tokens, active);
                cx.set_layout(row.indicator, parts.layout);
                cx.set_visual(row.indicator, parts.visual);
            }
        }
    }
}

fn tab_style(theme: &super::theme::UiTheme, mode: TabsTheme, active: bool, hovered: bool) -> Style {
    let mut layout = LayoutStyle::default();
    let mut visual = VisualStyle::default();
    layout.direction = FlexDirection::Column;
    layout.justify_content = JustifyContent::Center;
    layout.align_items = AlignItems::Center;
    layout.flex_grow = if mode == TabsTheme::Normal { 1.0 } else { 0.0 };
    layout.flex_shrink = if mode == TabsTheme::Tag { 0.0 } else { 1.0 };
    layout.padding = Edges::new(0.0, theme.px(SizeToken::PaddingLr(PaddingLr::S)), 0.0, 0.0);
    visual.cursor = Cursor::Pointer;
    // TDesign：未选中文字是 Secondary，hover 只换容器底色，不改文字色。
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

fn indicator_style(theme: &super::theme::UiTheme, active: bool) -> Style {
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
