//! `checkbox` 控件。
//!
//! 勾选态住在 DOM：方框里有没有对勾标记就是唯一真源。实例只保留 hover。

use std::sync::Arc;

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{
    AlignItems, Cursor, Element, EventFlow, FlexDirection, Icon, JustifyContent, Length, NodeData, TextVerticalAnchor,
    UiEvent, UiEventKind, VisualStyle,
};
use crate::geom::{Corners, Edges, Size};
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, bool_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, BorderToken, FontToken, PaddingLr, RadiusToken, Shade, SizeToken, TextToken};

/// 复选框值句柄：勾选状态直接写在方框节点上。
#[derive(Debug, Clone, Copy)]
pub struct Checkbox {
    /// 根节点（点击目标）。
    pub root: Element,
    boxed: Element,
    label: Element,
}

super::util::impl_widget_handle!(Checkbox);

pub(crate) struct CheckboxWidget {
    root: Element,
    boxed: Element,
    label: Element,
    hovered: bool,
    prev_hover: bool,
}

impl Checkbox {
    /// 从 XML 属性创建复选框。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let label = util_attr(attrs, "label").unwrap_or("");
        let checked = bool_attr(attrs, "checked", false);
        Self::build(cx, parent, label, checked)
    }

    /// 方框节点（样式探针 / 测试用）。
    #[must_use]
    pub fn box_root(&self) -> Element {
        self.boxed
    }

    /// 在父节点下建一个复选框。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, label: impl Into<Arc<str>>, checked: bool) -> Self {
        let handle = cx.mount_control(parent, CheckboxWidget::new());
        let (boxed, label_node) = {
            let children = cx.node(handle.root).expect("复选框根节点存在").child_nodes();
            (children[0], children[1])
        };
        cx.set_text(label_node, label);
        CheckboxWidget::write_checked(cx, boxed, checked);
        Self {
            root: handle.root,
            boxed,
            label: label_node,
        }
    }

    /// 写入勾选态：挂 / 摘对勾标记，并刷新方框配色。
    pub fn set_checked(&self, cx: &mut Ctx<'_>, checked: bool) {
        CheckboxWidget::write_checked(cx, self.boxed, checked);
    }

    /// 换标签文案。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.set_text(self.label, text);
    }
}

impl CheckboxWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            boxed: Element::default(),
            label: Element::default(),
            hovered: false,
            prev_hover: false,
        }
    }

    /// 勾选态 = 方框里有没有标记节点。
    fn is_checked(cx: &Ctx<'_>, boxed: Element) -> bool {
        cx.node(boxed).is_some_and(|node| !node.child_nodes().is_empty())
    }

    /// 方框视觉写入。transition 自动判断：
    /// - hovered 切换（prev≠cur）→ 0.2s
    /// - 其他（mount / checked 切换 / sync）→ 0.0
    fn apply_box(&mut self, cx: &mut Ctx<'_>, boxed: Element, checked: bool, hovered: bool) {
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let radius = theme.radius(RadiusToken::Default);
        let background = if checked {
            theme.brand(Shade::Base)
        } else {
            theme.bg(BgToken::Container)
        };
        let border = if checked || hovered {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        // transition：hover enter 0.2s 淡入；hover leave 瞬时（立即恢复）；checked 切换瞬时
        let transition = match (self.prev_hover, hovered) {
            (false, true) => 0.2,
            _ => 0.0,
        };
        cx.edit_layout(boxed, |layout| {
            layout.width = Length::px(icon);
            layout.height = Length::px(icon);
            layout.justify_content = JustifyContent::Center;
            layout.align_items = AlignItems::Center;
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(boxed, |visual| {
            visual.corner_radius = Corners::all(radius);
            visual.background = background;
            visual.border_color = border;
            visual.transition_duration = transition;
        });
        self.prev_hover = hovered;
    }

    /// 外部强制写 checked（不走 transition）。
    fn write_checked(cx: &mut Ctx<'_>, boxed: Element, checked: bool) {
        let existing = cx.node(boxed).and_then(|node| node.child_nodes().first().copied());
        match (checked, existing) {
            (true, None) => {
                let icon = cx.theme().px(SizeToken::Icon);
                let marker = cx.create_child(
                    boxed,
                    NodeData::Icon {
                        icon: Icon::Check,
                        size: icon,
                    },
                );
                let color = cx.theme().text(TextToken::Anti);
                cx.edit_layout(marker, |layout| *layout = crate::dom::LayoutStyle::default());
                cx.edit_visual(marker, |visual| visual.color = color);
            }
            (false, Some(marker)) => cx.remove(marker),
            _ => {}
        }
        // 外部强制同步：transition=0.0
        let hovered = false;
        let theme = cx.theme_shared();
        let icon = theme.px(SizeToken::Icon);
        let radius = theme.radius(RadiusToken::Default);
        let background = if checked {
            theme.brand(Shade::Base)
        } else {
            theme.bg(BgToken::Container)
        };
        let border = if hovered {
            theme.brand(Shade::Base)
        } else {
            theme.border(BorderToken::Level2)
        };
        cx.edit_layout(boxed, |layout| {
            layout.width = Length::px(icon);
            layout.height = Length::px(icon);
            layout.justify_content = JustifyContent::Center;
            layout.align_items = AlignItems::Center;
            layout.border = Edges::all(1.0);
        });
        cx.edit_visual(boxed, |visual| {
            visual.corner_radius = Corners::all(radius);
            visual.background = background;
            visual.border_color = border;
            visual.transition_duration = 0.0;
        });
    }
}

impl Widget for CheckboxWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::S));

        let root = cx.create(NodeData::Div);
        let color = theme.text(TextToken::Primary);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.gap = Size::new(gap, gap);
        });
        cx.edit_visual(root, |visual| {
            visual.cursor = Cursor::Pointer;
            visual.color = color;
        });

        let boxed = cx.create_child(root, NodeData::Div);
        let mut text_visual = VisualStyle::default();
        text_visual.inherit_color = true;
        text_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = cx.create_child(
            root,
            NodeData::Text {
                content: Arc::from(""),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        cx.set_layout(label, crate::dom::LayoutStyle::default());
        cx.set_visual(label, text_visual);

        self.root = root;
        self.boxed = boxed;
        self.label = label;
        self.apply_box(cx, boxed, false, false);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root && event.target != self.boxed {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            _ => return EventFlow::Pass,
        }
        let checked = Self::is_checked(cx, self.boxed);
        self.apply_box(cx, self.boxed, checked, self.hovered);
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let checked = Self::is_checked(cx, self.boxed);
        self.apply_box(cx, self.boxed, checked, self.hovered);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Checkbox {
    fn kind(&self) -> &'static str {
        "<Checkbox>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        self.set_checked(cx, value);
    }
}
