//! 浮层契约：声明值、实体条目与定位几何。
//!
//! 浮层是**独立根 + 独立 `Scene::push_layer`**：DOM 主树只有一个根，弹出层不能
//! 靠 `z_index` 抬到主树之上（它只在同级兄弟间生效）。每个浮层因此在实体表里
//! 有自己的根（`parent = None`），绘制时推进一个命名 Layer，命中时按栈序逆序
//! 优先于主树。
//!
//! 遮罩**不进 DOM**（与滚动条、光标同一思路）：它只是一块整窗矩形，由 `spec.mask`
//! 描述；有遮罩的浮层是模态的，未命中浮层内容时命中屏障会截断，事件不会漏到下层。
//!
//! 本模块只有纯值类型与纯几何：目标坐标由 [`OverlaySpec::origin`] 计算，实际写回
//! 实体表由 `layout` 层在布局期一次完成。这里不引用 `layout` / `scene` / `text` /
//! `platform`，也不碰实体表。

use crate::geom::{Color, Point, Rect, Size};

use super::handle::Element;

/// 浮层相对锚点贴哪一侧（空间不足时自动翻到对侧）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverlaySide {
    /// 锚点下方。
    #[default]
    Bottom,
    /// 锚点上方。
    Top,
    /// 锚点右侧。
    Right,
    /// 锚点左侧。
    Left,
}

/// 浮层在锚点的交叉轴上如何对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverlayAlign {
    /// 贴起始边。
    #[default]
    Start,
    /// 居中。
    Center,
    /// 贴结束边。
    End,
}

/// 浮层放在哪里。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    /// 相对整窗居中（对话框）。
    Center,
    /// 水平居中、贴顶边（全局消息提醒）。
    TopCenter {
        /// 相对顶边的额外下移，用于多条消息堆叠。
        offset_y: f64,
    },
    /// 贴住主树里某个 key 对应节点的盒子（下拉菜单 / 气泡）。
    Anchored {
        /// 锚点声明 key。
        anchor: Element,
        /// 贴哪一侧。
        side: OverlaySide,
        /// 交叉轴对齐。
        align: OverlayAlign,
    },
    /// 指定的窗口逻辑坐标（右键菜单）。
    At {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 贴窗口某一侧（Drawer 侧边面板）。
    WindowSide { side: OverlaySide },
}

/// 关闭策略：只描述"框架该拦什么"，关不关由 Widget 收到
/// [`crate::dom::RawCommand::OverlayDismiss`] 后自己决定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DismissPolicy {
    /// 不自动关闭（tooltip / 需要显式确认的对话框）。
    None,
    /// 只按 Esc 关闭。
    Escape,
    /// 只点浮层外部关闭。
    Outside,
    /// Esc 与点外部都关闭。
    #[default]
    All,
}

impl DismissPolicy {
    /// 是否拦截 Esc。
    #[must_use]
    pub const fn allows_escape(self) -> bool {
        matches!(self, Self::Escape | Self::All)
    }

    /// 是否把浮层外部的按下解读为关闭。
    #[must_use]
    pub const fn allows_outside(self) -> bool {
        matches!(self, Self::Outside | Self::All)
    }
}

/// 一层浮层的声明配置（纯值，随 `ViewTree` 每帧重建）。
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySpec {
    /// 放置方式。
    pub placement: Placement,
    /// 遮罩色：`None` 表示无遮罩且不拦截外部命中；`Some(TRANSPARENT)` 表示透明但拦截。
    pub mask: Option<Color>,
    /// 关闭策略。
    pub dismiss: DismissPolicy,
    /// 浮层与锚点之间的间距。
    pub gap: f64,
    /// 与窗口边缘保持的最小距离。
    pub margin: f64,
    /// 尺寸由内容决定（消息提示等短文本浮层），不补满视口。
    pub fit_content: bool,
}

impl Default for OverlaySpec {
    fn default() -> Self {
        Self {
            placement: Placement::Center,
            mask: None,
            dismiss: DismissPolicy::All,
            gap: 4.0,
            margin: 8.0,
            fit_content: false,
        }
    }
}

impl OverlaySpec {
    /// 整窗居中。
    #[must_use]
    pub fn centered() -> Self {
        Self::default()
    }

    /// 水平居中、贴顶边（消息提醒）。
    #[must_use]
    pub fn top_center() -> Self {
        Self {
            placement: Placement::TopCenter { offset_y: 0.0 },
            ..Self::default()
        }
    }

    /// 贴住主树里 `anchor` 对应节点的下方。
    #[must_use]
    pub fn anchored(anchor: Element) -> Self {
        Self {
            placement: Placement::Anchored {
                anchor,
                side: OverlaySide::Bottom,
                align: OverlayAlign::Start,
            },
            ..Self::default()
        }
    }

    /// 放在窗口的指定逻辑坐标。
    #[must_use]
    pub fn at(x: f64, y: f64) -> Self {
        Self {
            placement: Placement::At { x, y },
            ..Self::default()
        }
    }

    /// 贴窗口某一侧（Drawer 侧边面板）。
    #[must_use]
    pub fn window_side(side: OverlaySide) -> Self {
        Self {
            placement: Placement::WindowSide { side },
            ..Self::default()
        }
    }

    /// 改贴附侧（只对 [`Placement::Anchored`] 生效）。
    #[must_use]
    pub fn side(mut self, side: OverlaySide) -> Self {
        if let Placement::Anchored { side: slot, .. } = &mut self.placement {
            *slot = side;
        }
        self
    }

    /// 改交叉轴对齐（只对 [`Placement::Anchored`] 生效）。
    #[must_use]
    pub fn align(mut self, align: OverlayAlign) -> Self {
        if let Placement::Anchored { align: slot, .. } = &mut self.placement {
            *slot = align;
        }
        self
    }

    /// 顶部居中时相对顶边额外下移（多条消息堆叠）。
    #[must_use]
    pub fn offset_y(mut self, px: f64) -> Self {
        if let Placement::TopCenter { offset_y } = &mut self.placement {
            *offset_y = px.max(0.0);
        }
        self
    }

    /// 加遮罩（有遮罩即模态：外部命中被拦，事件不会漏到下层）。
    #[must_use]
    pub fn mask(mut self, color: Color) -> Self {
        self.mask = Some(color);
        self
    }

    /// 尺寸由内容决定：布局求解时传无约束（Auto），而不是补满视口。
    #[must_use]
    pub fn fit_content(mut self) -> Self {
        self.fit_content = true;
        self
    }

    /// 关闭策略。
    #[must_use]
    pub fn dismiss(mut self, policy: DismissPolicy) -> Self {
        self.dismiss = policy;
        self
    }

    /// 与锚点的间距。
    #[must_use]
    pub fn gap(mut self, px: f64) -> Self {
        self.gap = px.max(0.0);
        self
    }

    /// 与窗口边缘的最小距离。
    #[must_use]
    pub fn margin(mut self, px: f64) -> Self {
        self.margin = px.max(0.0);
        self
    }

    /// 是否拦截外部命中。
    #[must_use]
    pub const fn is_modal(&self) -> bool {
        self.mask.is_some()
    }

    /// 内容左上角的目标坐标（纯几何，不触碰实体表）。
    ///
    /// `anchor` 取不到时（key 已卸载）退化为整窗居中；空间不足时贴附侧翻转，
    /// 最后统一钳制到 `[margin, viewport - content - margin]`。
    /// 布局引擎在求解浮层根时直接以这个坐标作为绝对原点，不产生"先放原点再挪"的中间态。
    /// `stack_offset` 由布局层按同屏 `TopCenter` 浮层的累计高度给出，用于多条消息堆叠。
    #[must_use]
    pub fn origin(&self, viewport: Size, content: Size, anchor: Option<Rect>, stack_offset: f64) -> Point {
        let (x, y) = match (self.placement, anchor) {
            // 锚定浮层的锚点被卸载时，显式退化为整窗居中（不是静默兜底）。
            (Placement::Center, _) | (Placement::Anchored { .. }, None) => (
                (viewport.width - content.width) / 2.0,
                (viewport.height - content.height) / 2.0,
            ),
            (Placement::TopCenter { offset_y }, _) => (
                (viewport.width - content.width) / 2.0,
                self.margin + offset_y + stack_offset,
            ),
            (Placement::At { x, y }, _) => (x, y),
            (Placement::WindowSide { side }, _) => match side {
                OverlaySide::Left => (self.margin, self.margin),
                OverlaySide::Right => (viewport.width - content.width - self.margin, self.margin),
                OverlaySide::Top => (self.margin, self.margin),
                OverlaySide::Bottom => (self.margin, viewport.height - content.height - self.margin),
            },
            (Placement::Anchored { side, align, .. }, Some(rect)) => {
                let cross_x = |width: f64| match align {
                    OverlayAlign::Start => rect.min_x(),
                    OverlayAlign::Center => rect.min_x() + (rect.width() - width) / 2.0,
                    OverlayAlign::End => rect.max_x() - width,
                };
                let cross_y = |height: f64| match align {
                    OverlayAlign::Start => rect.min_y(),
                    OverlayAlign::Center => rect.min_y() + (rect.height() - height) / 2.0,
                    OverlayAlign::End => rect.max_y() - height,
                };
                match side {
                    OverlaySide::Bottom => {
                        let below = rect.max_y() + self.gap;
                        let above = rect.min_y() - self.gap - content.height;
                        let y = if below + content.height > viewport.height - self.margin && above >= self.margin {
                            above
                        } else {
                            below
                        };
                        (cross_x(content.width), y)
                    }
                    OverlaySide::Top => {
                        let above = rect.min_y() - self.gap - content.height;
                        let below = rect.max_y() + self.gap;
                        let y = if above < self.margin && below + content.height <= viewport.height - self.margin {
                            below
                        } else {
                            above
                        };
                        (cross_x(content.width), y)
                    }
                    OverlaySide::Right => {
                        let right = rect.max_x() + self.gap;
                        let left = rect.min_x() - self.gap - content.width;
                        let x = if right + content.width > viewport.width - self.margin && left >= self.margin {
                            left
                        } else {
                            right
                        };
                        (x, cross_y(content.height))
                    }
                    OverlaySide::Left => {
                        let left = rect.min_x() - self.gap - content.width;
                        let right = rect.max_x() + self.gap;
                        let x = if left < self.margin && right + content.width <= viewport.width - self.margin {
                            right
                        } else {
                            left
                        };
                        (x, cross_y(content.height))
                    }
                }
            }
        };
        Point::new(
            clamp_to_viewport(x, viewport.width, content.width, self.margin),
            clamp_to_viewport(y, viewport.height, content.height, self.margin),
        )
    }
}

fn clamp_to_viewport(value: f64, extent: f64, length: f64, margin: f64) -> f64 {
    let upper = (extent - length - margin).max(margin);
    value.max(margin).min(upper)
}

/// 实体表里的一层浮层：`root` 是独立根，同时充当浮层身份。
///
/// 归属不单独存字段：关闭请求的落点由 `root` 的 `owner`（创建它的 Widget）解析，
/// 与所有节点走同一条归属链，不存在第二份可能失同步的身份。
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayEntry {
    /// 放置 / 遮罩 / 关闭策略。
    pub spec: OverlaySpec,
    /// 内容子树的根实体（同时充当浮层身份）。
    pub root: Element,
}

impl OverlayEntry {
    /// 遮罩身份（栈序 + 根节点 + 颜色）；无遮罩的浮层不产生身份，它的增删不影响整窗像素。
    #[must_use]
    pub fn mask_identity(&self) -> Option<(Element, Color)> {
        self.spec.mask.map(|color| (self.root, color))
    }
}

#[cfg(test)]
mod tests {
    use super::OverlaySpec;
    use crate::geom::Size;

    #[test]
    fn top_center_stack_offset_shifts_only_y() {
        let spec = OverlaySpec::top_center().offset_y(24.0).fit_content();
        let viewport = Size::new(400.0, 300.0);
        let content = Size::new(100.0, 40.0);
        let first = spec.origin(viewport, content, None, 0.0);
        let second = spec.origin(viewport, content, None, 48.0);
        assert_eq!(first.x, second.x, "堆叠只改纵向位置");
        assert_eq!(second.y - first.y, 48.0);
    }
}
