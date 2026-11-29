//! `loading` 控件。

use super::ctx::Ctx;
use super::theme::{FontToken, PaddingLr, Shade, SizeToken, TextToken};
use super::util::font_spec;
use crate::dom::{
    AlignItems, Element, FlexDirection, Icon, LayoutStyle, NodeData, RawCommand, TextVerticalAnchor, VisualStyle,
};
use crate::geom::Size;
use std::sync::Arc;

/// 加载指示：转圈图标 + 可选文案。
///
/// `tick` 推进相位并自转图标，同时用 `wake_in` 预约下一帧——动画不依赖宿主的补帧策略。
pub struct Loading {
    /// 根节点。
    pub root: Element,
    icon: Element,
    label: Option<Element>,
    phase: f64,
    side: f64,
    /// 帧预约用的稳定标签。
    tag: Element,
}

impl Loading {
    /// 在父节点下建一个加载指示（`message` 为空时只有图标）。
    pub fn build(cx: &mut Ctx<'_>, parent: Element, message: &str) -> Self {
        let theme = cx.theme_shared();
        let side = 20.0;
        let gap = theme.px(SizeToken::PaddingLr(PaddingLr::Xs));

        let root = cx.create_child(parent, NodeData::Div);
        let mut layout = LayoutStyle::default();
        let visual = VisualStyle::default();
        layout.direction = FlexDirection::Row;
        layout.align_items = AlignItems::Center;
        layout.gap = Size::new(gap, gap);
        cx.set_layout(root, layout);
        cx.set_visual(root, visual.clone());

        let icon = cx.create_child(
            root,
            NodeData::Icon {
                icon: Icon::Spinner,
                size: side,
            },
        );
        let icon_layout = LayoutStyle::default();
        let mut icon_visual = VisualStyle::default();
        icon_visual.color = theme.brand(Shade::Base);
        cx.set_layout(icon, icon_layout);
        cx.set_visual(icon, icon_visual.clone());

        let label = (!message.is_empty()).then(|| {
            let label = cx.create_child(
                root,
                NodeData::Text {
                    content: Arc::from(message),
                    font: font_spec(theme.font(FontToken::BodyMedium)),
                },
            );
            let label_layout = LayoutStyle::default();
            let mut label_visual = VisualStyle::default();
            label_visual.color = theme.text(TextToken::Secondary);
            label_visual.text_vertical_anchor = TextVerticalAnchor::Cap;
            cx.set_layout(label, label_layout);
            cx.set_visual(label, label_visual.clone());
            label
        });

        let tag = icon;
        Self {
            root,
            icon,
            label,
            phase: 0.0,
            side,
            tag,
        }
    }

    /// 换文案（`None` 移除标签）。
    pub fn set_message(&mut self, cx: &mut Ctx<'_>, message: Option<&str>) {
        match (message, self.label) {
            (Some(text), Some(label)) => cx.set_text(label, text),
            (None, Some(label)) => {
                cx.remove(label);
                self.label = None;
            }
            (Some(text), None) => {
                let theme = cx.theme_shared();
                let label = cx.create_child(
                    self.root,
                    NodeData::Text {
                        content: Arc::from(text),
                        font: font_spec(theme.font(FontToken::BodyMedium)),
                    },
                );
                let layout = LayoutStyle::default();
                let mut visual = VisualStyle::default();
                visual.color = theme.text(TextToken::Secondary);
                visual.text_vertical_anchor = TextVerticalAnchor::Cap;
                cx.set_layout(label, layout);
                cx.set_visual(label, visual.clone());
                self.label = Some(label);
            }
            (None, None) => {}
        }
    }

    /// 推进相位：自转图标并预约下一帧。
    pub fn tick(&mut self, cx: &mut Ctx<'_>, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.phase = (self.phase + dt * 2.4) % std::f64::consts::TAU;
        let center = self.side / 2.0;
        let layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        visual.color = cx.theme().brand(Shade::Base);
        visual.transform = crate::geom::Affine::translate((center, center))
            * crate::geom::Affine::rotate(self.phase)
            * crate::geom::Affine::translate((-center, -center));
        cx.set_layout(self.icon, layout);
        cx.set_visual(self.icon, visual.clone());
        cx.wake_in(1.0 / 60.0, self.tag());
    }

    /// 图标节点（测试 / 锚定用）。
    #[must_use]
    pub fn icon_root(&self) -> Element {
        self.icon
    }

    /// 这条命令是否是自己的下一帧通知。
    #[must_use]
    pub fn is_timer(&self, command: &RawCommand) -> bool {
        matches!(command, RawCommand::Timer { tag, .. } if *tag == self.tag())
    }

    fn tag(&self) -> u64 {
        // 用图标节点当标签：同一实例稳定、不同实例互不冲突。
        self.tag.node().to_bits()
    }
}
