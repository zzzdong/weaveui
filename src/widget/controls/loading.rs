//! `loading` 控件。
//!
//! 文案是可选节点（`root` 的第二个子节点）；句柄直接增删 / 改写它，实例只负责自转。

#[cfg(feature = "markup")]
use super::util::attr as util_attr;
use super::util::font_spec;
use crate::dom::{AlignItems, Element, FlexDirection, Icon, NodeData, RawCommand, TextVerticalAnchor};
use crate::geom::Size;
#[cfg(feature = "markup")]
use crate::widget::controls::util::Attrs;
use crate::widget::ctx::{Ctx, Widget};
use crate::widget::theme::{FontToken, PaddingLr, Shade, SizeToken, TextToken};

/// 加载指示值句柄。
#[derive(Debug, Clone, Copy)]
pub struct Loading {
    /// 根节点。
    pub root: Element,
    icon: Element,
}

super::util::impl_widget_handle!(Loading);

pub(crate) struct LoadingWidget {
    root: Element,
    icon: Element,
    phase: f64,
    side: f64,
}

impl Loading {
    /// 从 XML 属性创建加载指示。
    #[cfg(feature = "markup")]
    pub fn from_xml(cx: &mut Ctx<'_>, parent: Element, attrs: &Attrs) -> Self {
        let message = util_attr(attrs, "message").unwrap_or("");
        Self::build(cx, parent, message)
    }

    /// 在父节点下建一个加载指示（`message` 为空时只有图标）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, message: &str) -> Self {
        let handle = cx.mount_control(parent, LoadingWidget::new());
        let icon = cx
            .node(handle.root)
            .and_then(|node| node.child_nodes().first().copied())
            .expect("加载指示必须有图标节点");
        let loading = Self {
            root: handle.root,
            icon,
        };
        if !message.is_empty() {
            loading.set_message(cx, Some(message));
        }
        loading
    }

    /// 换文案（`None` 移除标签节点）。
    pub fn set_message(&self, cx: &mut Ctx<'_>, message: Option<&str>) {
        let existing = cx.node(self.root).and_then(|node| node.child_nodes().get(1).copied());
        match (message, existing) {
            (Some(text), Some(label)) => cx.set_text(label, text),
            (Some(text), None) => self.add_label(cx, text),
            (None, Some(label)) => cx.remove(label),
            (None, None) => {}
        }
    }

    /// 图标节点（测试 / 锚定用）。
    #[must_use]
    pub fn icon_root(&self) -> Element {
        self.icon
    }

    fn add_label(&self, cx: &mut Ctx<'_>, text: &str) {
        let theme = cx.theme_shared();
        let label = cx.create_child(
            self.root,
            NodeData::Text {
                content: text.into(),
                font: font_spec(theme.font(FontToken::BodyMedium)),
            },
        );
        let color = theme.text(TextToken::Secondary);
        cx.edit_visual(label, |visual| {
            visual.color = color;
            visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        });
    }
}

impl LoadingWidget {
    fn new() -> Self {
        Self {
            root: Element::default(),
            icon: Element::default(),
            phase: 0.0,
            side: 20.0,
        }
    }

    fn apply_icon(&self, cx: &mut Ctx<'_>) {
        let center = self.side / 2.0;
        let color = cx.theme().brand(Shade::Base);
        let transform = crate::geom::Affine::translate((center, center))
            * crate::geom::Affine::rotate(self.phase)
            * crate::geom::Affine::translate((-center, -center));
        cx.edit_visual(self.icon, |visual| {
            visual.color = color;
            visual.transform = transform;
        });
    }

    fn tag(&self) -> u64 {
        self.icon.node().to_bits()
    }
}

impl Widget for LoadingWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let theme = cx.theme_shared();
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::Xs));

        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| {
            layout.direction = FlexDirection::Row;
            layout.align_items = AlignItems::Center;
            layout.gap = Size::new(gap, gap);
        });
        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::Spinner,
                size: self.side,
            },
        );
        self.root = root;
        self.icon = icon;
        self.apply_icon(cx);
        root
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_icon(cx);
        let label = cx.node(self.root).and_then(|node| node.child_nodes().get(1).copied());
        if let Some(label) = label {
            let color = cx.theme().text(TextToken::Secondary);
            cx.edit_visual(label, |visual| {
                visual.color = color;
                visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            });
        }
    }

    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.phase = (self.phase + dt * 2.4) % std::f64::consts::TAU;
        self.apply_icon(cx);
        cx.wake_in(1.0 / 60.0, self.tag());
    }

    fn on_command(&mut self, command: &RawCommand, _cx: &mut Ctx<'_>) -> bool {
        matches!(command, RawCommand::Timer { tag, .. } if *tag == self.tag())
    }
}

#[cfg(feature = "markup")]
use crate::widget::controls::util::WidgetHandle;

#[cfg(feature = "markup")]
impl WidgetHandle for Loading {
    fn kind(&self) -> &'static str {
        "<Loading>"
    }
    fn node(&self) -> Element {
        self.root
    }
    fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str) {
        self.set_message(cx, Some(value));
    }
}
