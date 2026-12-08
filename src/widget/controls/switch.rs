//! `switch` 控件。
//!
//! 打开状态住在 DOM：拇指的 `left` 是唯一真源。实例只保留 hover。

use crate::dom::{Cursor, Element, EventFlow, Length, NodeData, PointerEvents, UiEvent, UiEventKind};
use crate::geom::Corners;
#[cfg(feature = "markup")]
use crate::widget::controls::util::{Attrs, bool_attr};
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{BgToken, ControlHeight, Shade, SizeToken, TextToken};

/// 开关值句柄：打开状态直接写在节点上。
#[derive(Debug, Clone, Copy)]
pub struct Switch {
    /// 根节点（点击目标）。
    pub root: Element,
    thumb: Element,
}

super::util::impl_widget_handle!(Switch);

pub(crate) struct SwitchWidget {
    root: Element,
    thumb: Element,
    hovered: bool,
    prev_hover: bool,
}

impl Switch {
    /// 从 XML 属性创建开关。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let on = bool_attr(attrs, "on", false);
        Self::build(cx, parent, on)
    }

    /// 在父节点下建一个开关。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, on: bool) -> Self {
        let handle = cx.mount_control(parent, SwitchWidget::new());
        let thumb = {
            let children = cx.node(handle.root).expect("开关根节点存在").child_nodes();
            children[0]
        };
        SwitchWidget::write_on_static(cx, handle.root, thumb, on, false);
        Self {
            root: handle.root,
            thumb,
        }
    }

    /// 写入打开态：挪拇指 + 换轨道色（外部强制切换，不走 transition）。
    pub fn set_on(&self, cx: &mut Ctx<'_>, on: bool) {
        SwitchWidget::write_on_static(cx, self.root, self.thumb, on, false);
    }
}

impl SwitchWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            thumb: Element::default(),
            hovered: false,
            prev_hover: false,
        }
    }

    /// 尺寸由主题推出：高度是 Xxs 控件高，宽度按黄金比，拇指 = 高 − 4。
    fn metrics(cx: &Ctx<'_>) -> (f64, f64) {
        let height = cx.theme().px(SizeToken::Comp(ControlHeight::Xxs));
        ((height / 0.618).round(), height - 4.0)
    }

    fn is_on(cx: &Ctx<'_>, thumb: Element) -> bool {
        cx.node(thumb).is_some_and(|node| node.layout_style().inset.left > 2.0)
    }

    /// 开关视觉写入。
    /// track background：hover 切换时过渡（prev_hover 追踪）；on 切换瞬时（用户期望即时反馈）
    /// thumb：transition=0.0（位置/颜色都该瞬时）
    fn write_on(&mut self, cx: &mut Ctx<'_>, root: Element, thumb: Element, on: bool, hovered: bool) {
        let theme = cx.theme_shared();
        let (width, handle) = Self::metrics(cx);
        let height = handle + 4.0;
        let track = match (on, hovered) {
            (true, true) => theme.brand(Shade::Hover),
            (true, false) => theme.brand(Shade::Base),
            (false, true) => theme.gray(5),
            (false, false) => theme.bg(BgToken::SecondaryComponent),
        };
        let knob = theme.text(TextToken::Anti);
        // track background 过渡：hover enter 0.2s 淡入；hover leave 瞬时 0.0（立即恢复）；on 切换瞬时
        let track_transition = match (self.prev_hover, hovered) {
            (false, true) => 0.2, // enter 淡入
            _ => 0.0,             // leave / 不变 / on 切换都瞬时
        };
        cx.edit_layout(root, |layout| {
            layout.width = Length::px(width);
            layout.height = Length::px(height);
        });
        cx.edit_visual(root, |visual| {
            visual.corner_radius = Corners::all(height / 2.0);
            visual.cursor = Cursor::Pointer;
            visual.background = track;
            visual.transition_duration = track_transition;
        });
        cx.edit_layout(thumb, |layout| {
            layout.position = crate::dom::PositionType::Absolute;
            layout.inset.top = 2.0;
            layout.inset.left = if on { width - handle - 2.0 } else { 2.0 };
            layout.width = Length::px(handle);
            layout.height = Length::px(handle);
        });
        cx.edit_visual(thumb, |visual| {
            visual.corner_radius = Corners::all(handle / 2.0);
            visual.background = knob;
            visual.pointer_events = PointerEvents::None;
            visual.transition_duration = 0.0;
        });
        self.prev_hover = hovered;
    }

    /// 外部强制切换（不走 transition）。
    fn write_on_static(cx: &mut Ctx<'_>, root: Element, thumb: Element, on: bool, hovered: bool) {
        let theme = cx.theme_shared();
        let (width, handle) = Self::metrics(cx);
        let height = handle + 4.0;
        let track = match (on, hovered) {
            (true, true) => theme.brand(Shade::Hover),
            (true, false) => theme.brand(Shade::Base),
            (false, true) => theme.gray(5),
            (false, false) => theme.bg(BgToken::SecondaryComponent),
        };
        let knob = theme.text(TextToken::Anti);
        cx.edit_layout(root, |layout| {
            layout.width = Length::px(width);
            layout.height = Length::px(height);
        });
        cx.edit_visual(root, |visual| {
            visual.corner_radius = Corners::all(height / 2.0);
            visual.cursor = Cursor::Pointer;
            visual.background = track;
            visual.transition_duration = 0.0;
        });
        cx.edit_layout(thumb, |layout| {
            layout.position = crate::dom::PositionType::Absolute;
            layout.inset.top = 2.0;
            layout.inset.left = if on { width - handle - 2.0 } else { 2.0 };
            layout.width = Length::px(handle);
            layout.height = Length::px(handle);
        });
        cx.edit_visual(thumb, |visual| {
            visual.corner_radius = Corners::all(handle / 2.0);
            visual.background = knob;
            visual.pointer_events = PointerEvents::None;
            visual.transition_duration = 0.0;
        });
    }
}

impl Widget for SwitchWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let thumb = cx.create_child(root, NodeData::Div);
        self.root = root;
        self.thumb = thumb;
        self.write_on(cx, root, thumb, false, false);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target != self.root {
            return EventFlow::Pass;
        }
        match &event.kind {
            UiEventKind::PointerEnter { .. } => self.hovered = true,
            UiEventKind::PointerLeave { .. } => self.hovered = false,
            _ => return EventFlow::Pass,
        }
        let on = Self::is_on(cx, self.thumb);
        self.write_on(cx, self.root, self.thumb, on, self.hovered);
        EventFlow::Pass
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        let on = Self::is_on(cx, self.thumb);
        self.write_on(cx, self.root, self.thumb, on, self.hovered);
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Switch {
    fn kind(&self) -> &'static str {
        "<Switch>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool) {
        self.set_on(cx, value);
    }
}
