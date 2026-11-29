//! 悬停气泡：延时、锚定与浮层生命周期。
//!
//! 气泡不属于任何组件实例：它由 Runtime 自建一层浮层（`owner` 为空），因此组件
//! 卸载不会把它带走、也不需要组件参与。这里只读 DOM（找最近的 `tooltip` 属性）+
//! 写一层浮层，事件与焦点仍归主循环。

use std::sync::Arc;

use crate::dom::{
    DismissPolicy, Dom, Element, FontSpec, NodeData, OverlayAlign, OverlayEntry, OverlaySide, OverlaySpec, Placement,
    PointerEvents, Style, TextVerticalAnchor, WidgetId,
};
use crate::geom::{Corners, Edges};
use crate::widget::{BgToken, RadiusToken, TextToken, UiTheme};

/// 悬停到气泡出现的延时（秒）。
const TOOLTIP_DELAY: f64 = 0.5;

/// 气泡状态机：跟随悬停 → 计时 → 打开一层浮层。
#[derive(Default)]
pub(super) struct Tooltip {
    target: Option<Element>,
    open: bool,
    /// 绝对时钟到期时刻（`Some` 表示等待弹出）。
    deadline: Option<f64>,
    /// 打开中的气泡浮层根。
    overlay: Option<Element>,
}

impl Tooltip {
    /// 当前计时器的绝对到期时刻（没有待弹出气泡时为 `None`）。
    pub(super) fn deadline(&self) -> Option<f64> {
        self.deadline
    }

    /// 悬停变化后推进计时：换了目标就重排、到点才把 `open` 置真。
    pub(super) fn follow(&mut self, store: &Dom, hovered: Option<Element>, clock: f64) {
        let next = hovered.and_then(|id| nearest(store, id)).map(|(id, _)| id);
        if next != self.target {
            self.target = next;
            self.open = false;
            self.deadline = next.map(|_| clock + TOOLTIP_DELAY);
            return;
        }
        if !self.open
            && let Some(deadline) = self.deadline
            && clock >= deadline
        {
            self.open = true;
            self.deadline = None;
        }
    }

    /// 按当前状态同步浮层：打开时建一层独立根，关闭时连同内容子树删除。
    pub(super) fn sync_overlay(&mut self, store: &mut Dom, theme: &UiTheme) {
        if !self.open {
            if let Some(root) = self.overlay.take() {
                let _ = store.close_overlay(root);
            }
            return;
        }
        let Some((anchor, text)) = self.target.and_then(|id| nearest(store, id)) else {
            return;
        };
        if self.overlay.is_some() {
            return;
        }

        let mut root_style = Style::default();
        root_style.visual.pointer_events = PointerEvents::None;
        root_style.layout.padding = Edges::new(4.0, 8.0, 4.0, 8.0);
        root_style.visual.background = theme.bg(BgToken::Container);
        root_style.visual.corner_radius = Corners::all(theme.radius(RadiusToken::Default));
        let root = store.create_detached(WidgetId::default(), NodeData::Div, root_style);

        let mut text_style = Style::default();
        text_style.visual.pointer_events = PointerEvents::None;
        text_style.visual.color = theme.text(TextToken::Primary);
        text_style.visual.text_vertical_anchor = TextVerticalAnchor::Cap;
        let label = store.create_detached(
            WidgetId::default(),
            NodeData::Text {
                content: text,
                font: FontSpec {
                    size: 13.0,
                    ..FontSpec::default()
                },
            },
            text_style,
        );
        store.attach(root, label);
        store.push_overlay(OverlayEntry {
            spec: OverlaySpec {
                placement: Placement::Anchored {
                    anchor,
                    side: OverlaySide::Bottom,
                    align: OverlayAlign::Start,
                },
                fit_content: true,
                gap: 6.0,
                mask: None,
                dismiss: DismissPolicy::None,
                margin: 4.0,
            },
            root,
        });
        self.overlay = Some(root);
    }
}

/// 从命中节点向上找最近一条 tooltip；内层覆盖外层。
fn nearest(store: &Dom, id: Element) -> Option<(Element, Arc<str>)> {
    let mut current = Some(id);
    while let Some(id) = current {
        let node = store.get(id)?;
        if let Some(text) = node.tooltip() {
            return Some((id, Arc::clone(text)));
        }
        current = store.parent_of(id);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::dom::{Dom, NodeData};

    #[test]
    fn deadline_is_reset_when_the_target_changes() {
        let mut dom = Dom::new();
        let root = dom.root();
        let first = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        let second = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        dom.attach(root, first);
        dom.attach(root, second);
        dom.set_tooltip(first, Some("一".into()));
        dom.set_tooltip(second, Some("二".into()));

        let mut tooltip = Tooltip::default();
        tooltip.follow(&dom, Some(first), 1.0);
        assert_eq!(tooltip.deadline(), Some(1.0 + TOOLTIP_DELAY));

        // 换目标：计时重排，且不能沿用旧的到期时刻。
        tooltip.follow(&dom, Some(second), 5.0);
        assert_eq!(tooltip.deadline(), Some(5.0 + TOOLTIP_DELAY));

        // 到点前不打开；到点后打开并清空计时。
        tooltip.follow(&dom, Some(second), 5.0 + TOOLTIP_DELAY - 0.01);
        assert_eq!(tooltip.deadline(), Some(5.0 + TOOLTIP_DELAY));
        tooltip.follow(&dom, Some(second), 5.0 + TOOLTIP_DELAY);
        assert_eq!(tooltip.deadline(), None);
        assert!(tooltip.open);
    }

    #[test]
    fn nearest_walks_up_to_the_closest_tooltip() {
        let mut dom = Dom::new();
        let root = dom.root();
        let outer = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        let inner = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        dom.attach(root, outer);
        dom.attach(outer, inner);
        dom.set_tooltip(outer, Some("外层".into()));

        let (owner, text) = nearest(&dom, inner).expect("应找到外层 tooltip");
        assert_eq!(owner, outer);
        assert_eq!(text.as_ref(), "外层");
        assert!(nearest(&dom, root).is_none());
    }

    #[test]
    fn overlay_is_created_only_after_the_delay() {
        let mut dom = Dom::new();
        let root = dom.root();
        let button = dom.create_detached(WidgetId::default(), NodeData::Div, Style::default());
        dom.attach(root, button);
        dom.set_tooltip(button, Some("提示".into()));
        let theme = UiTheme::default();

        let mut tooltip = Tooltip::default();
        tooltip.follow(&dom, Some(button), 0.0);
        tooltip.sync_overlay(&mut dom, &theme);
        assert!(dom.overlays().is_empty(), "延时未到不能建浮层");

        tooltip.follow(&dom, Some(button), TOOLTIP_DELAY);
        tooltip.sync_overlay(&mut dom, &theme);
        assert_eq!(dom.overlays().len(), 1);
        let layer = dom.overlays()[0].root;
        assert!(dom.contains(layer), "气泡根已入表");

        // 关闭后浮层被摘掉，节点也随之删除。
        tooltip.follow(&dom, None, TOOLTIP_DELAY + 1.0);
        tooltip.sync_overlay(&mut dom, &theme);
        assert!(dom.overlays().is_empty());
        assert!(!dom.contains(layer));
    }
}
