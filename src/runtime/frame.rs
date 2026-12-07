//! 帧流水线：事件 → 命令 → 失效聚合 → tick → 布局 → 渲染。
//!
//! 顺序不能交换：事件里 Widget 直写 DOM、DOM 在写入点记失效，布局才看得到新几何；
//! 渲染必须在布局之后。静止帧靠 `Damage::take()` 返回 `None` 提前返回，
//! 不建场景、不光栅化、不 present。

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use crate::dom::behavior;
use crate::dom::{
    AuxButton, Cursor, Dom, EditAction, Effect, Element, ImageData, KEY_TAB, Node, NodeData, PointerButton,
    PointerEvents, PrimitiveState, RawCommand, RawEventKind, SceneHit, UiEvent, UiEventKind, Wake, WidgetId, hit_scene,
};
use crate::geom::{Point, Rect, Size, intersection, is_identity, round_out, to_physical_size};
use crate::layout::{FlexLayout, LayoutEngine};
use crate::render::SceneImage;
use crate::scene::{CaretPhase, FrameBuffer, Renderer, VelloRenderer};
use crate::text::TextEngine;
use crate::widget::{RouteReport, UiRuntime};

use super::{
    Damage, PlatformHost,
    caret::{CARET_PERIOD, CaretBlink, next_frame_delay},
    drag::DragState,
    env::{FrameEnv, scroll_extent_of},
    input,
    measure::TextMeasures,
    overlay,
    tooltip::Tooltip,
};

/// 连击判定窗口（秒）：两次按下的间隔在此之内才算双击。
const MULTI_CLICK_SECONDS: f64 = 0.4;

/// 一帧的观察口。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameReport {
    /// 处理的原始事件数。
    pub events: usize,
    /// 被认领并处理的跨线程消息数（未认领 / 落点已卸载的不计）。
    pub messages: usize,
    /// 交给路由器的命令数。
    pub commands: usize,
    /// 命令路由结果。
    pub routed: RouteReport,
    /// 推进了几个活跃 tick 实体。
    pub ticks: usize,
    /// 执行的布局后回调数。
    pub after_layouts: usize,
    /// 实际重画的物理区域。
    pub region: Option<Rect>,
    /// 场景组装耗时（毫秒）；无重画帧为 0。
    pub build_ms: f64,
    /// 光栅化与拷回耗时（毫秒）；无重画帧为 0。
    pub raster_ms: f64,
}

impl FrameReport {
    /// 静止帧：没有事件、消息、命令、协调、tick，也没有重画。
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.events == 0 && self.messages == 0 && self.commands == 0 && self.ticks == 0 && self.region.is_none()
    }
}

/// Runtime：持有全部跨帧子系统，一窗口一份。
pub struct Runtime {
    /// Widget 层：结构事实树 + 命令路由，Runtime 只经由它驱动。
    ui: UiRuntime,
    store: Dom,
    damage: Damage,
    /// 待派发事件 + 被动捕获面的旁路命令（只在事件穿过遮罩策略后才入队）。
    events: Vec<(RawEventKind, Option<Element>, Option<RawCommand>)>,
    commands: Vec<RawCommand>,
    layout_dirty: Vec<Element>,
    active_ticks: HashSet<Element>,
    focused: Option<Element>,
    /// 按下后持有指针捕获的实体（拖拽、滚动条拖动都靠它收后续移动）。
    capture: Option<Element>,
    pressed: Option<Element>,
    /// 右键按下时的落点；抬起落在同一实体才产生 `ContextClick`。
    secondary_pressed: Option<Element>,
    /// 辅助按键按下时的落点与按键；抬起时两者都一致才产生 `AuxClick`。
    aux_pressed: Option<(Element, AuxButton)>,
    hovered: Option<Element>,
    /// 悬停气泡（Runtime 自建，不进组件实例表）。
    tooltip: Tooltip,
    /// 主键按下后的拖放候选；超过阈值才成为真正的拖动。
    drag: Option<DragState>,
    pointer: Point,
    caret: CaretBlink,
    cursor: Cursor,
    /// 宿主显式请求的失焦（下一帧经 `apply_focus` 统一派发 Blur / LostFocus）。
    blur_pending: bool,
    /// 本帧事件可用的剪贴板快照（只在可能用到时读宿主，避免高频事件打开系统剪贴板）。
    frame_clipboard: Option<Arc<str>>,
    /// 本帧要写回宿主的剪贴板文本（拷贝 / 剪切）。
    pending_clipboard: Vec<String>,
    /// 模态浮层打开前的焦点：遮罩消失后归还给它。
    modal_focus: Option<Element>,
    /// 全窗口唯一的字形测量引擎：布局与插入符定位共用同一份缓存。
    measures: Rc<TextEngine>,
    /// 窗口时钟（秒）：`dt` 的累加。撤销合并窗口、连击判定都用它。
    clock: f64,
    /// 上一次按下的实体与时刻（连击判定）。
    last_click: Option<(Element, f64)>,
    /// 当前连击次数（1 = 单击，上限 3）。
    clicks: u8,
    scale: f64,
    viewport: Size,
    wake: Wake,
    /// 整窗背景位图（终端 / 视频 / 画布）：不进声明树，由渲染后端先铺底。
    background_image: Option<ImageData>,
    frame: FrameBuffer,
    renderer: Box<dyn Renderer>,
    layout: Box<dyn LayoutEngine>,
}

impl Runtime {
    /// 按逻辑视口尺寸创建（DPI = 1）。
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_buffers(width, height, width, height, 1.0)
    }

    /// 唯一的构造入口：逻辑视口、物理缓冲尺寸与 DPI 一次确定。
    ///
    /// 帧缓冲与渲染上下文都是按物理尺寸分配的大对象；`scaled` 旧实现先 `new` 再整体覆盖，
    /// 等于把这两份各分配两次（DPR=2 时首帧瞬时浪费十几 MB）。
    fn with_buffers(width: u32, height: u32, physical_width: u32, physical_height: u32, scale: f64) -> Self {
        let measures = Rc::new(TextEngine::new());
        Self {
            ui: UiRuntime::new(),
            store: Dom::new(),
            damage: Damage::default(),
            events: Vec::new(),
            commands: Vec::new(),
            layout_dirty: Vec::new(),
            active_ticks: HashSet::new(),
            focused: None,
            capture: None,
            pressed: None,
            secondary_pressed: None,
            aux_pressed: None,
            hovered: None,
            tooltip: Tooltip::default(),
            drag: None,
            pointer: Point::default(),
            caret: CaretBlink::default(),
            cursor: Cursor::Default,
            blur_pending: false,
            modal_focus: None,
            frame_clipboard: None,
            pending_clipboard: Vec::new(),
            measures: Rc::clone(&measures),
            clock: 0.0,
            last_click: None,
            clicks: 1,
            scale,
            viewport: Size::new(width as f64, height as f64),
            wake: Wake::Never,
            background_image: None,
            frame: FrameBuffer::new(physical_width, physical_height),
            renderer: Box::new(VelloRenderer::new(physical_width, physical_height, scale)),
            layout: Box::new(FlexLayout::new(
                width as f64,
                height as f64,
                Box::new(TextMeasures(measures)),
            )),
        }
    }

    /// 业务侧挂载 Widget 的入口。
    pub fn ui_mut(&mut self) -> &mut UiRuntime {
        &mut self.ui
    }

    /// 注册跨线程消息的唤醒回调（平台层接线用）。
    ///
    /// `Mailbox::send` 投递后调用它，通常是对该窗口发一次重绘请求；不注册时
    /// 消息在下一次帧到达（离屏测试不需要注册）。
    pub fn set_mailbox_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.ui.mailbox_hub().set_wake(wake);
    }

    /// 挂载一个**保留式**组件：`build` 只跑一次，之后它在事件里直接改 DOM。
    ///
    /// 返回的句柄同时绑定实例身份与 DOM 根；布局、命中、绘制、焦点共用同一条底座。
    pub fn mount(&mut self, component: impl crate::widget::Component) -> crate::widget::WidgetHandle {
        self.ui.mount(&mut self.store, component)
    }

    /// 按 id 取回组件本体（宿主驱动业务状态用）。
    #[must_use]
    pub fn component_mut<T: crate::widget::Component>(&mut self, id: WidgetId) -> Option<&mut T> {
        self.ui.component_mut(id)
    }

    /// 卸载组件：删 DOM 子树并保留其旧像素作为损伤。
    pub fn unmount(&mut self, id: WidgetId) -> bool {
        let Some(root) = self.ui.root_of(id) else {
            return false;
        };
        let dead = |node: Element| self.store.belongs_to(node, root);
        let (focus_dead, capture_dead, pressed_dead, secondary_dead, aux_dead, hover_dead) = (
            self.focused.is_some_and(dead),
            self.capture.is_some_and(dead),
            self.pressed.is_some_and(dead),
            self.secondary_pressed.is_some_and(dead),
            self.aux_pressed.is_some_and(|(node, _)| dead(node)),
            self.hovered.is_some_and(dead),
        );
        let drag_dead = self.drag.as_ref().is_some_and(|drag| dead(drag.source()));
        // 各处都有 contains 兜底，但惰性清理会让死节点继续影响拖动与光标损伤；
        // 删除前先按子树收尾，之后子树已不可遍历。
        if focus_dead && let Some(focused) = self.focused.take() {
            self.damage_caret(focused);
            self.caret.reset();
        }
        if capture_dead {
            self.capture = None;
        }
        if pressed_dead {
            self.pressed = None;
        }
        if secondary_dead {
            self.secondary_pressed = None;
        }
        if aux_dead {
            self.aux_pressed = None;
        }
        if hover_dead {
            self.hovered = None;
            self.cursor = Cursor::Default;
        }
        if drag_dead {
            self.drag = None;
        }
        self.active_ticks.retain(|node| !self.store.belongs_to(*node, root));
        self.ui.unmount(&mut self.store, id)
    }

    /// 结构删除后的运行时收尾：`Dom::remove_subtree` 报告了被删节点，这里把
    /// 仍指向它们的「当前目标」统一清掉。
    ///
    /// 组件可以在任意 `Ctx` 写入点删掉自己的子树，这条路径不经过 `Runtime::unmount`。
    /// 不在这里收尾的话：焦点停在死节点上会让键盘静默失效、悬停不变会让光标与
    /// 气泡滞留、`capture` / `drag` 不清理会让拖动状态永远挂着。
    fn reconcile_removed(&mut self, removed: &[Element]) {
        let gone = |id: Element| removed.contains(&id);
        if self.focused.is_some_and(gone) {
            self.focused = None;
            self.caret.reset();
        }
        if self.hovered.is_some_and(gone) {
            self.hovered = None;
            // 气泡锚在旧节点上：即使本帧没有后续指针事件，也必须立即收掉。
            self.tooltip.follow(&self.store, None, self.clock);
            self.tooltip.sync_overlay(&mut self.store, self.ui.theme());
        }
        if self.capture.is_some_and(gone) {
            self.capture = None;
        }
        if self.pressed.is_some_and(gone) {
            self.pressed = None;
        }
        if self.secondary_pressed.is_some_and(gone) {
            self.secondary_pressed = None;
        }
        if self.aux_pressed.is_some_and(|(node, _)| gone(node)) {
            self.aux_pressed = None;
        }
        if self.drag.as_ref().is_some_and(|drag| gone(drag.source())) {
            self.drag = None;
        }
        if self.modal_focus.is_some_and(gone) {
            self.modal_focus = None;
        }
        self.active_ticks.retain(|node| !gone(*node));
    }

    /// 只读实体表。
    #[must_use]
    pub fn store(&self) -> &Dom {
        &self.store
    }

    /// 逻辑视口尺寸。
    #[must_use]
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// 当前 DPI 缩放（逻辑像素 → 设备像素）。
    ///
    /// 自绘内容（终端 / 画布）需要按它把逻辑尺寸换算成位图尺寸；不要用
    /// `frame().width() / viewport().width()` 自己反推。
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// 设置 DPI 缩放：重建物理帧缓冲并通知渲染后端。
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.01);
        let physical = to_physical_size(self.viewport, self.scale);
        let (width, height) = (physical.width as u32, physical.height as u32);
        self.frame = FrameBuffer::new(width, height);
        self.renderer.resize(width, height, self.scale);
        // 后端在 resize 时重建：背景位图要重新交给它，否则下一帧就丢了。
        self.sync_background_image();
        // 帧缓冲是新建的全透明缓冲：不整窗重画就会留下空白/旧像素。
        self.damage
            .mark(crate::geom::rect(0.0, 0.0, width as f64, height as f64));
    }

    /// 持久帧缓冲（只读，像素级验证与上屏用）。
    #[must_use]
    pub fn frame(&self) -> &FrameBuffer {
        &self.frame
    }

    /// 替换布局后端。
    pub fn set_layout(&mut self, layout: Box<dyn LayoutEngine>) {
        self.layout = layout;
    }

    /// 替换渲染后端。
    pub fn set_renderer(&mut self, renderer: Box<dyn Renderer>) {
        self.renderer = renderer;
        self.sync_background_image();
    }

    /// 设置整窗背景位图（终端 / 视频 / 画布这类"整个画布就是一帧像素"的内容）。
    ///
    /// 位图不进入声明树、不参与布局，由后端按画布物理尺寸 1:1 铺底，再叠场景图元。
    /// 像素尺寸必须等于 `frame()` 的尺寸；不一致时后端忽略它并回退到背景色
    /// （改窗口尺寸后需要重新设置）。只有 `Arc` 身份变化才登记整窗重绘。
    pub fn set_background_image(&mut self, image: Option<ImageData>) {
        if self.background_image == image {
            return;
        }
        self.background_image = image;
        self.sync_background_image();
        self.damage.mark_logical(
            crate::geom::rect(0.0, 0.0, self.viewport.width, self.viewport.height),
            self.scale,
        );
    }

    /// 把声明层位图交给后端（尺寸校验失败时 `SceneImage` 为 `None`，后端回退背景色）。
    fn sync_background_image(&mut self) {
        let image = self
            .background_image
            .as_ref()
            .and_then(|data| SceneImage::from_rgba8(data.width, data.height, Arc::clone(&data.pixels)));
        self.renderer.set_background_image(image);
    }

    /// 按 DPI 缩放建物理帧缓冲（窗口宿主用）；布局视口仍是逻辑尺寸。
    #[must_use]
    pub fn scaled(logical_width: u32, logical_height: u32, scale: f64) -> Self {
        let scale = scale.max(0.01);
        let physical = to_physical_size(Size::new(logical_width as f64, logical_height as f64), scale);
        Self::with_buffers(
            logical_width,
            logical_height,
            physical.width as u32,
            physical.height as u32,
            scale,
        )
    }

    /// 窗口尺寸变化：重建帧缓冲与后端，整窗重画。
    pub fn resize(&mut self, physical_width: u32, physical_height: u32) {
        let scale = self.scale;
        let logical_width = physical_width as f64 / scale;
        let logical_height = physical_height as f64 / scale;
        self.viewport = Size::new(logical_width, logical_height);
        self.frame = FrameBuffer::new(physical_width, physical_height);
        self.set_layout(Box::new(FlexLayout::new(
            logical_width,
            logical_height,
            Box::new(TextMeasures(Rc::clone(&self.measures))),
        )));
        self.renderer.resize(physical_width, physical_height, scale);
        self.sync_background_image();
        self.damage.mark(crate::geom::rect(
            0.0,
            0.0,
            physical_width as f64,
            physical_height as f64,
        ));
        // 视口就是主树根的可用空间：尺寸变了必须按新视口重排一次，
        // 否则几何停在旧视口上（声明里的 stretch 子项全都不跟着变）。
        self.mark_layout_dirty(self.store.root());
    }

    /// 当前允许 IME 的聚焦输入框矩形（开关与候选窗定位）。
    ///
    /// 只有 `NodeData::TextInput { ime: true, .. }` 参与：普通输入框恒允许，被动捕获面
    /// （终端 / 游戏画布）默认关闭——否则输入 ASCII 命令会被系统 IME 组合成汉字。
    ///
    /// 浮层是独立根，焦点可能在浮层里的输入框上，所以主树之外还要逐层找一遍。
    #[must_use]
    pub fn focused_ime_rect(&self) -> Option<Rect> {
        if let Some(rect) = Self::find_ime_input(&self.store, self.store.root(), self.focused) {
            return Some(rect);
        }
        self.store
            .overlays()
            .iter()
            .find_map(|entry| Self::find_ime_input(&self.store, entry.root, self.focused))
    }

    fn find_ime_input(store: &Dom, id: Element, focused: Option<Element>) -> Option<Rect> {
        let node = store.get(id)?;
        if focused == Some(id) && matches!(&node.data, NodeData::TextInput { ime: true, .. }) {
            return Some(node.layout.bounds());
        }
        for child in store.children(id) {
            if let Some(rect) = Self::find_ime_input(store, *child, focused) {
                return Some(rect);
            }
        }
        None
    }

    /// 还要不要下一帧，返回**精确剩余秒数**：动画 / 惯性 `Some(0.0)`，
    /// 聚焦输入框 `Some(≈0.53)`，静止 `None`。
    ///
    /// 取两路里更早的那个到期时刻：活跃 tick 的 `Wake` 与插入符的下一次翻转。
    #[must_use]
    pub fn frame_delay(&self) -> Option<f64> {
        let caret = self
            .caret_target()
            .map(|_| (CARET_PERIOD - self.caret.elapsed).max(0.0));
        let widget_timer = self
            .ui
            .next_timer_deadline()
            .map(|deadline| (deadline - self.clock).max(0.0));
        let tooltip_timer = self.tooltip.deadline().map(|deadline| (deadline - self.clock).max(0.0));
        let timer = match (widget_timer, tooltip_timer) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (value, None) | (None, value) => value,
        };
        next_frame_delay(!self.active_ticks.is_empty(), self.wake, caret, timer)
    }

    /// 指针移动。
    pub fn pointer_move(&mut self, x: f64, y: f64) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::PointerMove { x, y }, None);
    }

    /// 指针按下。
    pub fn pointer_down(&mut self, x: f64, y: f64) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::PointerDown { x, y }, None);
    }

    /// 指针抬起；与按下命中同一实体才算一次点击。
    pub fn pointer_up(&mut self, x: f64, y: f64) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::PointerUp { x, y }, None);
    }

    /// 次键（右键）按下：不推进交互态、不改焦点、不参与拖拽捕获。
    pub fn secondary_down(&mut self, x: f64, y: f64) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::SecondaryDown { x, y }, None);
    }

    /// 次键（右键）抬起；与按下命中同一实体才产生 `ContextClick`。
    pub fn secondary_up(&mut self, x: f64, y: f64) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::SecondaryUp { x, y }, None);
    }

    /// 辅助按键按下：不推进交互态、不改焦点、不参与拖拽捕获。
    pub fn aux_down(&mut self, x: f64, y: f64, button: AuxButton) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::AuxDown { x, y, button }, None);
    }

    /// 辅助按键抬起；落点与按键都与按下一致才产生 `AuxClick`。
    pub fn aux_up(&mut self, x: f64, y: f64, button: AuxButton) {
        self.pointer = Point::new(x, y);
        self.push(RawEventKind::AuxUp { x, y, button }, None);
    }

    /// 指针移出窗口（平台层的 `CursorLeft` 调这里）。
    ///
    /// 只清悬停，不清按压 / 捕获——拖出窗口再回来仍应继续拖动。
    pub fn pointer_leave(&mut self) {
        self.push(RawEventKind::PointerLeave, None);
    }

    /// 滚轮 / 触控板增量（逻辑像素）。
    ///
    /// 符号是**滚动偏移增量**：正 = 内容上移、露出下方内容（滚轮向"下"翻），
    /// 与 winit 的 `MouseScrollDelta` 相反——平台层负责取负换算。
    pub fn wheel(&mut self, delta_x: f64, delta_y: f64) {
        let passive = self.passive_focus_target().map(|target| RawCommand::Wheel {
            target,
            delta_x,
            delta_y,
        });
        self.push_passive(RawEventKind::Wheel { delta_x, delta_y }, passive);
    }

    /// 键盘输入（送到当前焦点）。
    pub fn key(&mut self, name: &str, text: Option<&str>, ctrl: bool, shift: bool) {
        self.key_with_alt(name, text, ctrl, shift, false);
    }

    /// 键盘输入，额外携带 Alt；焦点在被动捕获面上时同时上报原始按键命令。
    pub fn key_with_alt(&mut self, name: &str, text: Option<&str>, ctrl: bool, shift: bool, alt: bool) {
        let kind = RawEventKind::KeyPress {
            name: Arc::from(name),
            text: text.map(Arc::from),
            ctrl,
            shift,
        };
        // 原语事件仍按派发时的焦点送达；旁路命令只记录目标 Widget，
        // 且必须等浮层策略放行后才入队（模态遮罩不能让底层被动面收到按键）。
        let passive = self.passive_focus_target().map(|target| RawCommand::Key {
            target,
            name: Arc::from(name),
            text: text.map(Arc::from),
            ctrl,
            shift,
            alt,
        });
        self.push_passive(kind, passive);
    }

    /// 焦点是否落在被动键盘捕获面上。
    fn passive_focus_target(&self) -> Option<WidgetId> {
        let id = self.focused?;
        let node = self.store.get(id)?;
        if matches!(&node.data, NodeData::TextInput { passive: true, .. }) {
            self.widget_for(id)
        } else {
            None
        }
    }

    /// IME 组合区更新。
    pub fn ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        let kind = RawEventKind::ImePreedit {
            text: Arc::from(text),
            cursor,
        };
        self.push(kind, None);
    }

    /// IME 提交。
    pub fn ime_commit(&mut self, text: &str) {
        let passive = self.passive_focus_target().map(|target| RawCommand::Key {
            target,
            name: Arc::from("Ime"),
            text: Some(Arc::from(text)),
            ctrl: false,
            shift: false,
            alt: false,
        });
        self.push_passive(RawEventKind::ImeCommit { text: Arc::from(text) }, passive);
    }

    /// IME 取消。
    pub fn ime_cancel(&mut self) {
        self.push(RawEventKind::ImeCancel, None);
    }

    /// 显式聚焦。
    ///
    /// 旧焦点先收 `Blur`、新焦点再收 `Focus`：交互态是原语状态，必须由事件推进，
    /// 否则会出现"两个输入框同时是 Focused"（光标画两处、IME 指向错的框）。
    pub fn focus(&mut self, id: Element) {
        if self.focused == Some(id) {
            return;
        }
        if let Some(previous) = self.focused.replace(id) {
            self.damage_caret(previous);
            self.push(RawEventKind::Blur, Some(previous));
        }
        self.damage_caret(id);
        self.caret.reset();
        self.push(RawEventKind::Focus, Some(id));
    }

    /// 失焦（下一帧生效，Widget 会收到 `LostFocus`）。
    ///
    /// 不能在这里直接清 `focused`：原语 `Blur` 与 Widget `LostFocus` 都要经过
    /// `apply_focus` 同一条路径，否则控件（如 Input）的 `focused` 标志收不到
    /// 通知，焦点环会残留。
    pub fn blur(&mut self) {
        self.blur_pending = true;
    }

    /// 当前焦点输入框（没有焦点时为 `None`）。
    #[must_use]
    pub fn focused(&self) -> Option<Element> {
        self.focused
    }

    /// 把焦点实体的盒子登记为损伤，让旧光标像素被下一帧重绘覆盖。
    fn damage_caret(&mut self, id: Element) {
        if let Some(node) = self.store.get(id) {
            self.damage.mark_logical(node.layout.bounds(), self.scale);
        }
    }

    /// 对焦点输入框执行编辑动作（右键菜单 / 控件联动的入口）。
    ///
    /// 与编辑快捷键走同一套原语实现（`RawEventKind::Edit`）；没有焦点时静默忽略。
    pub fn edit(&mut self, action: EditAction) {
        if let Some(id) = self.focused {
            self.apply_edit(id, action);
        }
    }

    /// 把编辑动作投给指定输入框；目标不是当前焦点就静默忽略（焦点是唯一入口）。
    fn apply_edit(&mut self, target: Element, action: EditAction) {
        if self.focused == Some(target) {
            self.push(RawEventKind::Edit(action), Some(target));
        }
    }

    /// 按句柄聚焦；命中返回 `true`。焦点只能落在输入框（含被动捕获面）上。
    pub fn focus_node(&mut self, id: Element) -> bool {
        if !matches!(
            self.store.get(id).map(|node| &node.data),
            Some(NodeData::TextInput { .. })
        ) {
            return false;
        }
        let mut report = FrameReport::default();
        self.apply_focus(Some(id), &mut report);
        true
    }

    /// 聚焦第一个被动键盘捕获面（`NodeData::TextInput` 的 `passive`）；返回是否找到。
    ///
    /// 终端 / 画布这类"连接建立后接管键盘"的场景用它，不需要宿主自己遍历实体表。
    pub fn focus_passive(&mut self) -> bool {
        let Some(id) = input::passive_capture(&self.store) else {
            return false;
        };
        let mut report = FrameReport::default();
        self.apply_focus(Some(id), &mut report);
        true
    }

    /// 跑一帧。
    pub fn run_frame(&mut self, host: &mut dyn PlatformHost, dt: f64) -> FrameReport {
        let mut report = FrameReport::default();
        self.wake = Wake::Never;
        // 禁用会把节点标成 PointerEvents::None；原语因此变 inert，但焦点还留在
        // 原节点上会让光标继续闪。焦点是运行时事实，必须在这里随禁用一起收尾。
        if self.focused.is_some_and(|id| {
            self.store
                .get(id)
                .is_some_and(|node| node.visual().pointer_events == PointerEvents::None)
        }) {
            self.apply_focus(None, &mut report);
        }
        // 窗口时钟：撤销合并窗口与连击判定都按它算，dt 由宿主给（离屏单测可控）。
        if dt.is_finite() && dt > 0.0 {
            self.clock += dt;
        }
        // 主题变化：保留式 Widget 先把自己的节点幂等重写一遍，再做事件与布局。
        if self.ui.take_theme_dirty() {
            let outcomes = self.ui.sync_widgets(&mut self.store);
            self.ui.route_tick_outcomes(outcomes, self.clock);
        }
        let tick_ids: Vec<Element> = self.active_ticks.iter().copied().collect();

        // 宿主显式失焦与输入事件走同一条 apply_focus：原语收 Blur、Widget 收 LostFocus，
        // 旧光标区域登记损伤，三个事实缺一不可。
        if std::mem::take(&mut self.blur_pending) {
            self.apply_focus(None, &mut report);
        }

        // 0a. 控件在上一帧排队的编辑动作：回到事件期执行，与快捷键同一条路径。
        // 放在取事件之前，`wants_clipboard` 才会把排队中的 Paste 算进去。
        for edit in self.ui.take_edits() {
            self.apply_edit(edit.target, edit.action);
        }

        // 0. 事件 → 命中 → 沿祖先路由 → 原语行为
        let events = std::mem::take(&mut self.events);
        report.events = events.len();
        // 剪贴板只在可能用到它的事件上读一次：读系统剪贴板要打开系统资源，
        // 鼠标移动 / 悬停这类高频事件不该为它付钱。
        let wants_clipboard = events.iter().any(|(kind, _, _)| {
            matches!(kind, RawEventKind::Edit(EditAction::Paste))
                || matches!(kind, RawEventKind::KeyPress { ctrl: true, .. })
        });
        self.frame_clipboard = if wants_clipboard {
            host.clipboard().map(Arc::from)
        } else {
            None
        };
        for (kind, hint, passive) in events {
            self.handle_raw_event(kind, hint, passive, &mut report);
        }
        // 悬停气泡：命中变化后重新计时，到点后由 `sync_overlay` 建浮层。
        self.tooltip.follow(&self.store, self.hovered, self.clock);
        // 副作用在帧边界一次做完：写剪贴板 + 更新指针形状。
        for text in std::mem::take(&mut self.pending_clipboard) {
            host.set_clipboard(&text);
        }
        self.sync_cursor(host);

        // 0.5 跨线程消息 → 归属实例（不冒泡）。固定在事件之后、命令之前：
        // message 里直写 DOM 的失效并入本帧 drain，产出的命令随后随命令期路由。
        let messages = self.ui.take_messages();
        if !messages.is_empty() {
            report.messages = self.ui.dispatch_messages(&mut self.store, messages);
        }

        // 1. 命令 → Widget（Widget 定时器到期也走同一条冒泡链）
        let mut commands = std::mem::take(&mut self.commands);
        commands.extend(self.ui.take_due_timers(self.clock));
        report.commands = commands.len();
        report.routed = self.ui.route(&mut self.store, commands, self.clock);

        // 1b. Widget 帧 tick：动画相位 / 消息到期轮询都在这里推进。
        // 放在路由之后，本帧刚 push 的消息、刚 show 的浮层下一行就能被 tick 看到；
        // tick 产出的命令留在路由器里，下一轮 run 处理。
        let tick_outcomes = self.ui.tick(dt, &mut self.store);
        self.ui.route_tick_outcomes(tick_outcomes, self.clock);
        // 控件（自绘内容）排队的写剪贴板请求：与事件期的 `Effect::Clipboard`
        // 同一条副作用通道，在这里一次交给宿主。
        for text in self.ui.take_clipboard() {
            host.set_clipboard(&text);
        }

        // 1c. tooltip：延时到点后建一层独立浮层（不进组件实例表）。
        self.tooltip.sync_overlay(&mut self.store, self.ui.theme());

        // 1d. 活跃的视觉过渡动画：拦截层在 set_visual 里登记，这里每帧插值推进。
        // run_transitions 内部会登记 damage（record_write_damage），下一行统一 drain。
        if self.store.run_transitions(dt) {
            self.wake = self.wake.merge(Wake::Now);
        }

        // 2. Widget 的写入直接落在 DOM 上：帧内统一 drain 一次。
        let mut inv = self.store.take_invalidations();
        // 结构删除由 `Dom` 直接报告：焦点 / 悬停 / 捕获 / 拖放不能停在死节点上。
        if !inv.removed.is_empty() {
            self.reconcile_removed(&inv.removed);
            self.sync_cursor(host);
            // 收尾本身可能关掉悬停气泡（一层浮层）：并入同一帧，否则它的旧像素
            // 要等到下一次损伤才会被覆盖。
            let after = self.store.take_invalidations();
            if let Some(rect) = after.damage {
                inv.damage = Some(inv.damage.map_or(rect, |existing| existing.union(rect)));
            }
            inv.layout.extend(after.layout);
            inv.mask_changed |= after.mask_changed;
        }
        if let Some(rect) = inv.damage {
            self.damage.mark_logical(rect, self.scale);
        }
        if inv.mask_changed {
            // 保留式 Widget 开/关带遮罩的浮层：整窗重画，焦点从被遮住的主树交出去。
            self.damage.mark_logical(
                crate::geom::rect(0.0, 0.0, self.viewport.width, self.viewport.height),
                self.scale,
            );
            if self.store.top_modal_root().is_some() {
                // 打开前记下焦点，遮罩期间主树不可交互。
                if self.modal_focus.is_none() {
                    self.modal_focus = self.focused;
                }
                self.apply_focus(None, &mut report);
                self.update_hover(None, &mut report);
            } else if let Some(previous) = self.modal_focus.take() {
                // 遮罩消失：把焦点还给打开它的输入框（可能已随结构卸载）。
                let restore = self.store.contains(previous);
                self.apply_focus(restore.then_some(previous), &mut report);
            }
        }
        for id in crate::layout::dirty::lift(&self.store, &inv.layout) {
            self.mark_layout_dirty(id);
        }

        // 3. tick（只处理帧首已活跃的实体，本帧新激活的下一帧再推进）
        report.ticks = self.tick_active(tick_ids, dt, &mut report);

        // 4. 插入符相位 + 布局（布局必须在写树之后，渲染必须在布局之后）
        // 浮层根也在这一步由布局引擎以目标原点一次写回；几何只有这一个来源。
        self.advance_caret(dt);
        let dirty = std::mem::take(&mut self.layout_dirty);
        for rect in self.layout.relayout(&mut self.store, &dirty) {
            self.damage.mark_logical(rect, self.scale);
        }

        // 4b. 布局后回调：本帧请求的实例在最终 bounds 下写像素内容。
        // 产生的失效补一次 drain，损伤并入本帧渲染；回调里改布局的请求按契约
        // 留到下一帧生效（脏区已标记）。
        report.after_layouts = self.ui.dispatch_after_layout(&mut self.store);
        let inv = self.store.take_invalidations();
        if let Some(rect) = inv.damage {
            self.damage.mark_logical(rect, self.scale);
        }
        if !inv.layout.is_empty() {
            for id in crate::layout::dirty::lift(&self.store, &inv.layout) {
                self.mark_layout_dirty(id);
            }
        }

        // 5. 渲染 + 上屏：损伤钳到帧内并整数对齐，避免 blit 越界。
        if let Some(raw) = self.damage.take() {
            let viewport = crate::geom::rect(0.0, 0.0, self.frame.width() as f64, self.frame.height() as f64);
            if let Some(region) = intersection(round_out(raw), viewport) {
                let caret = self.caret_phase();
                let stats = self.renderer.render(&self.store, &mut self.frame, region, caret);
                host.present(&self.frame, region);
                report.build_ms = stats.build_ms;
                report.raster_ms = stats.raster_ms;
                report.region = Some(region);
            }
        }
        report
    }

    /// 处理一条原始事件：命中、悬停、浮层策略与指针状态机。
    ///
    /// 从 `run_frame` 抽出后，帧流水线只保留编排（事件 → 命令 → tick → 布局 → 渲染），
    /// 交互策略与坐标/焦点落点集中在同一个方法里。每个分支都是「本事件到此为止」，
    /// 因此原来的 `continue` 在这里是 `return`。
    fn handle_raw_event(
        &mut self,
        kind: RawEventKind,
        hint: Option<Element>,
        passive: Option<RawCommand>,
        report: &mut FrameReport,
    ) {
        // 按键与 IME 只送到焦点：没有焦点就丢掉，绝不能按坐标兜底。
        let targeted = matches!(
            kind,
            RawEventKind::KeyPress { .. }
                | RawEventKind::ImePreedit { .. }
                | RawEventKind::ImeCommit { .. }
                | RawEventKind::ImeCancel
        );
        // 焦点是**派发时刻**的事实：入队时的 hint 只对 Focus / Blur / Edit 有意义。
        // 模态焦点陷阱必须用当前焦点判断，否则送往模态内输入框的按键会被误吞。
        let hint = if targeted { self.focused } else { hint };
        // Tab / Shift+Tab 是焦点遍历，不属于任何原语，也不归浮层策略管。
        // 例外：键盘已被被动捕获面接管时，Tab 是业务输入（终端里就是制表符），
        // 不能再顺手把焦点切走——`Runtime::key` 已把它作为 `RawCommand::Key` 上报，
        // 这里必须把它放行到路由，否则那个旁路命令会随本次提前返回一起丢掉。
        if let RawEventKind::KeyPress { name, shift, .. } = &kind
            && name.as_ref() == KEY_TAB
        {
            if self.passive_focus_target().is_none() {
                self.focus_step(*shift, report);
            } else if let Some(command) = passive {
                self.commands.push(command);
            }
            return;
        }

        // PointerLeave 不查命中（指针已在窗口外），直接收住旧悬停与拖放。
        if matches!(kind, RawEventKind::PointerLeave) {
            self.update_hover(None, report);
            self.cancel_drag(self.pointer);
            return;
        }

        // 只有指针类事件需要命中：按键 / IME / 编辑动作是「送给焦点」的，
        // 对它们做全树命中纯属浪费（命中是 O(整棵树) 的几何查询）。
        let pointer_event = matches!(
            kind,
            RawEventKind::PointerMove { .. }
                | RawEventKind::PointerDown { .. }
                | RawEventKind::PointerUp { .. }
                | RawEventKind::SecondaryDown { .. }
                | RawEventKind::SecondaryUp { .. }
                | RawEventKind::AuxDown { .. }
                | RawEventKind::AuxUp { .. }
                | RawEventKind::Wheel { .. }
        );
        let scene_hit = if pointer_event {
            hit_scene(&self.store, self.pointer)
        } else {
            // 非指针事件只需要「栈顶浮层」这一个事实（Esc 与焦点陷阱用）。
            SceneHit {
                node: None,
                mask: None,
                layer: None,
                top: self.store.overlays().last().map(|entry| entry.root),
            }
        };
        let hit = scene_hit.node;

        let dragged = match &kind {
            RawEventKind::PointerMove { x, y } => {
                self.advance_drag(Point::new(*x, *y));
                false
            }
            RawEventKind::PointerUp { .. } => self.finish_drag(hit),
            _ => false,
        };
        // 悬停变化由命中改变的一方（这里）直接报告给旧目标；不这样做，
        // 离开的节点会永远停在 Hovered（绘制层只读 state.interaction）。
        if matches!(
            kind,
            RawEventKind::PointerMove { .. }
                | RawEventKind::PointerDown { .. }
                | RawEventKind::PointerUp { .. }
                | RawEventKind::SecondaryDown { .. }
                | RawEventKind::SecondaryUp { .. }
                | RawEventKind::AuxDown { .. }
                | RawEventKind::AuxUp { .. }
        ) {
            self.update_hover(hit, report);
        }

        // 浮层策略只产出动作；主循环照动作投递关闭请求、丢弃事件、收住指针状态。
        let action = overlay::resolve(&kind, hint, &scene_hit, &self.store, targeted);
        if let Some(key) = action.dismiss {
            self.push_dismiss(key);
        }
        if action.consumed {
            return;
        }
        if action.blocked_by_mask {
            self.pressed = None;
            self.secondary_pressed = None;
            self.aux_pressed = None;
            self.capture = None;
            self.cancel_drag(self.pointer);
            return;
        }
        // 事件确实穿过浮层策略：现在才把被动捕获面的旁路命令放进路由。
        if let Some(command) = passive {
            self.commands.push(command);
        }

        // 右键：不派发给原语、不推进交互态，只在抬起落点一致时产出一条命令。
        if matches!(
            kind,
            RawEventKind::SecondaryDown { .. } | RawEventKind::SecondaryUp { .. }
        ) {
            match &kind {
                RawEventKind::SecondaryDown { x, y } => {
                    self.secondary_pressed = hit;
                    // 右键落在输入框上时接管焦点（与原生一致）：菜单动作要投给焦点
                    // 输入框，所以必须先让它拿到焦点；落在别处不改变焦点。
                    if let Some(id) = hit
                        && let Some(focus) = self.focus_target(id)
                    {
                        self.apply_focus(Some(focus), report);
                    }
                    if let Some(id) = hit {
                        self.route_widget_event(
                            id,
                            UiEventKind::PointerDown {
                                button: PointerButton::Secondary,
                                x: *x,
                                y: *y,
                            },
                        );
                    }
                }
                RawEventKind::SecondaryUp { x, y } => {
                    if self.secondary_pressed == hit
                        && let Some(id) = hit
                        && let Some(widget) = self.widget_for(id)
                    {
                        self.commands.push(RawCommand::ContextClick {
                            target: widget,
                            key: id,
                            x: self.pointer.x,
                            y: self.pointer.y,
                        });
                    }
                    if let Some(id) = hit {
                        self.route_widget_event(
                            id,
                            UiEventKind::PointerUp {
                                button: PointerButton::Secondary,
                                x: *x,
                                y: *y,
                            },
                        );
                    }
                    self.secondary_pressed = None;
                }
                _ => {}
            }
            return;
        }

        // 辅助按键：与右键同规则，但按 (落点, 按键) 配对，不改动原语状态。
        if matches!(kind, RawEventKind::AuxDown { .. } | RawEventKind::AuxUp { .. }) {
            match &kind {
                RawEventKind::AuxDown { button, x, y } => {
                    self.aux_pressed = hit.map(|id| (id, *button));
                    if let Some(id) = hit {
                        self.route_widget_event(
                            id,
                            UiEventKind::PointerDown {
                                button: PointerButton::Aux(*button),
                                x: *x,
                                y: *y,
                            },
                        );
                    }
                }
                RawEventKind::AuxUp { button, x, y } => {
                    if self.aux_pressed == hit.map(|id| (id, *button))
                        && let Some(id) = hit
                        && let Some(widget) = self.widget_for(id)
                    {
                        self.commands.push(RawCommand::AuxClick {
                            target: widget,
                            key: id,
                            button: *button,
                        });
                    }
                    if let Some(id) = hit {
                        self.route_widget_event(
                            id,
                            UiEventKind::PointerUp {
                                button: PointerButton::Aux(*button),
                                x: *x,
                                y: *y,
                            },
                        );
                    }
                    self.aux_pressed = None;
                }
                _ => {}
            }
            return;
        }

        // 滚动条是覆盖层：命中优先于内容，否则右边缘那几个像素永远点不到。
        let bar = if matches!(kind, RawEventKind::PointerDown { .. }) {
            self.scrollbar_at(hit)
        } else {
            None
        };
        // 按下后移动指针属于"拖拽"：必须回到捕获的实体，否则拖出输入框 / 滑块就丢事件。
        let capture = match kind {
            RawEventKind::PointerMove { .. } => self.capture,
            _ => None,
        };
        let start = match (hint, capture, bar, hit) {
            (Some(id), _, _, _) => id,
            (None, _, Some(id), _) => id,
            (None, Some(id), None, _) => id,
            // 按键 / IME 在派发时用**当前**焦点：同帧里先点击聚焦再按键时，
            // push 时刻的焦点还是旧值，不能用它决定落点。
            (None, None, None, _) if targeted => {
                let Some(focused) = self.focused else { return };
                focused
            }
            (None, None, None, Some(id)) => id,
            (None, None, None, None) => {
                // 在内容外松手：没有命中目标，但捕获仍要收尾，否则拖动状态永远挂着。
                if matches!(kind, RawEventKind::PointerUp { .. }) {
                    if let Some(capture) = self.capture.take() {
                        self.dispatch(capture, &kind, report);
                    }
                    self.pressed = None;
                }
                return;
            }
        };
        // 连击要在派发之前登记：原语据本次按下的次数决定"定位光标 / 选词 / 全选"。
        if matches!(kind, RawEventKind::PointerDown { .. }) && bar.is_none() {
            self.register_click(start);
        }
        self.route(start, &kind, report);

        let widget_event = match &kind {
            RawEventKind::PointerMove { x, y } => Some(UiEventKind::PointerMove { x: *x, y: *y }),
            RawEventKind::PointerDown { x, y } => Some(UiEventKind::PointerDown {
                button: PointerButton::Primary,
                x: *x,
                y: *y,
            }),
            RawEventKind::PointerUp { x, y } => Some(UiEventKind::PointerUp {
                button: PointerButton::Primary,
                x: *x,
                y: *y,
            }),
            RawEventKind::Wheel { delta_x, delta_y } => Some(UiEventKind::Wheel {
                delta_x: *delta_x,
                delta_y: *delta_y,
            }),
            _ => None,
        };
        if let Some(kind) = widget_event {
            self.route_widget_event(start, kind);
        }

        match &kind {
            RawEventKind::PointerDown { x, y } => {
                self.capture = Some(start);
                // 点滚动条不算点击、也不改焦点（与原生滚动条一致）。
                self.pressed = bar.is_none().then_some(start);
                if bar.is_none() {
                    self.begin_drag(start, Point::new(*x, *y));
                    // 点击输入框才接管键盘焦点；点主树别处一律失焦（IME 与光标跟着收）。
                    // 浮层内的按压不改变主树焦点：否则「粘贴」这类菜单项会先把目标
                    // 输入框失焦，编辑动作无处可投。
                    match (self.focus_target(start), self.store.in_overlay(start)) {
                        (Some(focus), _) => self.apply_focus(Some(focus), report),
                        (None, false) => self.apply_focus(None, report),
                        (None, true) => {}
                    }
                }
            }
            RawEventKind::PointerUp { .. } => {
                // 点击命令带上被点中的节点：Widget 直接比句柄就知道点的是哪个控件。
                if !dragged
                    && self.pressed == Some(start)
                    && let Some(widget) = self.widget_for(start)
                {
                    // 连击次数在按下时已登记；抬起落在同一实体，直接带上。
                    let clicks = match self.last_click {
                        Some((last, _)) if last == start => self.clicks,
                        _ => 1,
                    };
                    self.commands.push(RawCommand::Click {
                        target: widget,
                        key: Some(start),
                        clicks,
                    });
                }
                // 松开时把 PointerUp 也送进捕获目标，拖动状态才能确定性收尾。
                if let Some(capture) = self.capture.take()
                    && capture != start
                {
                    self.dispatch(capture, &kind, report);
                }
                self.pressed = None;
            }
            _ => {}
        }
    }

    /// 把关闭请求投给浮层的归属 Widget。
    fn push_dismiss(&mut self, root: Element) {
        let Some(widget) = self.store.owner_of(root) else {
            return;
        };
        self.commands.push(RawCommand::overlay_dismiss(widget, root));
    }

    /// 事件沿祖先链路由：原语认领即停，否则交给父节点。
    ///
    /// 不冒泡曾导致"滚轮落在滚动容器里的普通子节点上被吞掉"：容器收不到滚动。
    fn route(&mut self, start: Element, kind: &RawEventKind, report: &mut FrameReport) {
        let mut current = Some(start);
        while let Some(target) = current {
            if self.dispatch(target, kind, report) {
                break;
            }
            current = self.store.parent_of(target);
        }
    }

    /// 把节点级事件沿 DOM 祖先链投给 Widget。
    fn route_widget_event(&mut self, target: Element, kind: UiEventKind) {
        let event = UiEvent::new(kind, target);
        let _ = self.ui.route_event(&mut self.store, &event);
    }

    /// 把事件交给单个实体，返回它是否认领了该事件。
    fn dispatch(&mut self, target: Element, kind: &RawEventKind, report: &mut FrameReport) -> bool {
        let Some(node) = self.store.get(target) else {
            return true;
        };
        let widget = node.owner;
        let layout = node.layout;
        let env = self.make_env(target, kind);
        // 事件坐标是世界坐标，布局盒是局部坐标：是否在盒内由这里用同一份变换反算，
        // 行为层不重新推导（否则 transform 节点会得出相反结论）。
        let pointer_local = match kind {
            RawEventKind::PointerMove { x, y }
            | RawEventKind::PointerDown { x, y }
            | RawEventKind::PointerUp { x, y } => crate::dom::world_to_local(&self.store, target, Point::new(*x, *y)),
            _ => None,
        };
        let pointer_inside = pointer_local.is_none_or(|local| layout.bounds().contains(local));
        // 字段级拆分借用：数据 / 样式只读、状态可变，三者同源，不需要克隆整个节点。
        let (effects, claimed) = {
            let Some(node) = self.store.node_mut(target) else {
                return true;
            };
            let Node {
                data,
                layout_style,
                visual,
                layout,
                state,
                ..
            } = node;
            let style = crate::dom::StyleRef {
                layout: &*layout_style,
                visual: &*visual,
            };
            let mut ctx = behavior::PrimitiveCtx::new(target, widget, data, style, layout, &env)
                .with_pointer_inside(pointer_inside);
            if let Some(point) = pointer_local {
                ctx = ctx.with_pointer_local(point);
            }
            (
                behavior::on_event(&ctx, state, kind),
                behavior::claims(data, style, kind),
            )
        };

        if self.focused == Some(target) {
            self.caret.reset();
        }
        self.apply_effects(&effects, target, report);

        // 原语直接声明"不认领"时继续沿父链派发（滚动到边界让祖先接力）。
        if effects.iter().any(|effect| matches!(effect, Effect::Unhandled)) {
            return false;
        }
        claimed
    }

    /// 切换焦点：旧焦点收 `Blur`、新焦点收 `Focus`。
    ///
    /// 点同一目标也要重发 `Focus`：按下这一步已经把它的交互态改成 `Pressed`，
    /// 不收敛回 `Focused` 的话不会再出现插入符。
    fn apply_focus(&mut self, next: Option<Element>, report: &mut FrameReport) {
        let next = next.filter(|id| self.store.contains(*id));
        if self.focused == next {
            if let Some(id) = next {
                self.dispatch(id, &RawEventKind::Focus, report);
            }
            return;
        }
        let previous = self.focused;
        self.focused = next;
        if let Some(previous) = previous {
            self.damage_caret(previous);
            self.dispatch(previous, &RawEventKind::Blur, report);
            self.route_widget_event(previous, UiEventKind::LostFocus);
        }
        if let Some(next) = next {
            self.damage_caret(next);
            self.dispatch(next, &RawEventKind::Focus, report);
            self.route_widget_event(next, UiEventKind::GotFocus);
        }
        self.caret.reset();
    }

    /// Tab / Shift+Tab：按声明顺序在可聚焦实体之间循环（两端回卷）。
    fn focus_step(&mut self, backwards: bool, report: &mut FrameReport) {
        let focusables = self.focusables();
        if focusables.is_empty() {
            self.apply_focus(None, report);
            return;
        }
        let current = self
            .focused
            .and_then(|id| focusables.iter().position(|candidate| *candidate == id));
        let next = match current {
            Some(index) if backwards => (index + focusables.len() - 1) % focusables.len(),
            Some(index) => (index + 1) % focusables.len(),
            None if backwards => focusables.len() - 1,
            None => 0,
        };
        self.apply_focus(Some(focusables[next]), report);
    }

    fn focusables(&self) -> Vec<Element> {
        input::focusables(&self.store)
    }

    fn focus_target(&self, start: Element) -> Option<Element> {
        input::focus_target(&self.store, start)
    }

    fn cursor_for(&self, start: Option<Element>) -> Cursor {
        input::cursor_for(&self.store, start)
    }

    /// 悬停迁移：命中变了就向旧目标派发 `PointerLeave`、向新目标派发 `PointerEnter`。
    ///
    /// 原语侧只对自己那一个实体收事实（旧节点可能已被删除，那就没有原语可派）。
    ///
    /// Widget 侧沿 DOM 祖先链投递并按 Widget 去重，**不能按 Widget 链差过滤**：
    /// 事件携带的是命中节点，同一个 Widget 内换子项（列表换行、开关轨道换成把手）
    /// 也必须让控件知道"离开的是哪一项、进入的是哪一项"；链差会让内联控件收不到事件。
    fn update_hover(&mut self, next: Option<Element>, report: &mut FrameReport) {
        if self.hovered == next {
            return;
        }
        let (x, y) = (self.pointer.x, self.pointer.y);
        let old = self.hovered;
        self.hovered = next;
        if let Some(old) = old
            && self.store.contains(old)
        {
            self.dispatch(old, &RawEventKind::PointerLeave, report);
            self.route_widget_event(old, UiEventKind::PointerLeave { x, y });
        }
        if let Some(next) = next {
            self.route_widget_event(next, UiEventKind::PointerEnter { x, y });
        }
    }

    fn sync_cursor(&mut self, host: &mut dyn PlatformHost) {
        let cursor = self.cursor_for(self.hovered);
        if cursor != self.cursor {
            self.cursor = cursor;
            host.set_cursor(cursor);
        }
    }

    /// 推进插入符相位；翻相时只损伤焦点输入框，其余部分不动。
    fn advance_caret(&mut self, dt: f64) {
        let Some(id) = self.caret_target() else {
            self.caret.reset();
            return;
        };
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.caret.elapsed += dt;
        let mut flipped = false;
        while self.caret.elapsed >= CARET_PERIOD {
            self.caret.elapsed -= CARET_PERIOD;
            self.caret.visible = !self.caret.visible;
            flipped = true;
        }
        if flipped && let Some(node) = self.store.get(id) {
            let rect = node.layout.bounds();
            self.damage.mark_logical(rect, self.scale);
        }
    }

    /// 当前画插入符的实体：焦点是输入框，且不在组合期（组合期常亮，无需排帧）。
    fn caret_target(&self) -> Option<Element> {
        let id = self.focused?;
        let node = self.store.get(id)?;
        match &node.state.primitive {
            PrimitiveState::TextInput(input) if !input.editor.is_composing() => Some(id),
            _ => None,
        }
    }

    fn caret_phase(&self) -> CaretPhase {
        CaretPhase {
            target: self.caret_target(),
            visible: self.caret.visible,
        }
    }

    fn push(&mut self, kind: RawEventKind, target: Option<Element>) {
        self.events.push((kind, target, None));
    }

    /// 与被动捕获面旁路命令一起入队；命令在浮层策略放行后才进路由。
    fn push_passive(&mut self, kind: RawEventKind, passive: Option<RawCommand>) {
        self.events.push((kind, None, passive));
    }

    /// 主键按下：若命中的 Widget 提供负载，登记拖放候选。
    fn begin_drag(&mut self, target: Element, start: Point) {
        if self.drag.is_some() {
            return;
        }
        let Some(key) = self.store.contains(target).then_some(target) else {
            return;
        };
        let mut current = Some(target);
        let mut seen = Vec::new();
        while let Some(node) = current {
            if let Some(widget) = self.store.owner_of(node)
                && !seen.contains(&widget)
            {
                seen.push(widget);
                if let Some(payload) = self.ui.drag_payload(widget, target) {
                    self.drag = Some(DragState::new(target, widget, key, payload, start));
                    return;
                }
            }
            current = self.store.parent_of(node);
        }
    }

    /// 捕获移动：跨过阈值后产出 Start，之后每次移动产出 Move。
    fn advance_drag(&mut self, point: Point) {
        let Some(state) = self.drag.as_mut() else {
            return;
        };
        if self.capture != Some(state.source()) {
            return;
        }
        let commands = state.move_to(point);
        self.commands.extend(commands);
    }

    /// 抬起：只有真正进入拖动才结算；返回是否吞掉本次 Click。
    fn finish_drag(&mut self, hit: Option<Element>) -> bool {
        let Some(state) = self.drag.take() else {
            return false;
        };
        if !state.is_active() {
            return false;
        }

        let target = hit.and_then(|id| {
            let key = id;
            let mut current = Some(id);
            let mut seen = Vec::new();
            while let Some(node) = current {
                if let Some(widget) = self.store.owner_of(node)
                    && !seen.contains(&widget)
                {
                    seen.push(widget);
                    if self.ui.accepts_drop(widget, id, state.payload()) {
                        return Some((widget, key));
                    }
                }
                current = self.store.parent_of(node);
            }
            None
        });
        let dropped = target.is_some();
        if let Some((widget, key)) = target {
            self.commands.push(state.drop_command(widget, key, self.pointer));
        }
        self.commands.push(state.end(dropped, self.pointer));
        true
    }

    /// 丢失指针 / 遮罩拦截 / 源实体删除时取消拖放。
    ///
    /// 取消事实由 `RawCommand::DragEnd { dropped: false }` 单跳送达源 Widget，
    /// 不再额外发一条指针事件。
    fn cancel_drag(&mut self, point: Point) {
        if let Some(state) = self.drag.take()
            && state.is_active()
        {
            self.commands.push(state.end(false, point));
        }
    }

    fn mark_layout_dirty(&mut self, id: Element) {
        if !self.layout_dirty.contains(&id) {
            self.layout_dirty.push(id);
        }
    }

    /// 目标自身或任一祖先是否有非恒等 `transform`。
    ///
    /// 有变换时脏区不能用局部盒推导：绘制被祖先矩阵搬到了别处。
    /// 变换是低频能力，先整窗兜底，保证正确性优先。
    fn ancestor_chain_has_transform(&self, target: Element) -> bool {
        let mut current = Some(target);
        while let Some(id) = current {
            let Some(node) = self.store.get(id) else {
                return false;
            };
            if !is_identity(&node.style().visual.transform) {
                return true;
            }
            current = node.parent;
        }
        false
    }

    fn apply_effects(&mut self, effects: &[Effect], target: Element, _report: &mut FrameReport) {
        // 变换子树的精确脏区需要祖先链 × 旧∪新 AABB；在动画接入前先保守整窗重画。
        // 常见事件只产出命令 / 唤醒，不产生几何变化，这时连祖先链都不用爬。
        let needs_geometry = effects
            .iter()
            .any(|effect| matches!(effect, Effect::Repaint(_) | Effect::Relayout));
        let transformed = needs_geometry && self.ancestor_chain_has_transform(target);
        let full = crate::geom::rect(0.0, 0.0, self.viewport.width, self.viewport.height);
        for effect in effects {
            match effect {
                Effect::Repaint(rect) => {
                    self.damage
                        .mark_logical(if transformed { full } else { *rect }, self.scale);
                }
                Effect::Relayout => {
                    // 节点自身矩形也并入损伤：滚动条、边框与容器留白不随子节点移动，
                    // 只靠子节点的旧∪新矩形盖不住它们。
                    if transformed {
                        self.damage.mark_logical(full, self.scale);
                    } else if let Some(node) = self.store.get(target) {
                        let rect = node.layout.bounds();
                        self.damage.mark_logical(rect, self.scale);
                    }
                    self.mark_layout_dirty(target);
                }
                Effect::Command(command) => self.commands.push(command.clone()),
                Effect::Clipboard(text) => self.pending_clipboard.push(text.clone()),
                Effect::Wake(wake) if *wake != Wake::Never => {
                    self.active_ticks.insert(target);
                    self.wake = self.wake.merge(*wake);
                }
                Effect::Wake(_) => {}
                // 只影响路由，不产帧内副作用
                Effect::Unhandled => {}
            }
        }
    }

    fn tick_active(&mut self, ids: Vec<Element>, dt: f64, report: &mut FrameReport) -> usize {
        let mut next_wake = Wake::Never;
        let mut ticks = 0;
        for id in ids {
            if !self.store.contains(id) {
                self.active_ticks.remove(&id);
                continue;
            }
            let widget = self.widget_for(id);
            let scroll_extent = self.store.get(id).map(scroll_extent_of);
            let env = FrameEnv {
                scroll_extent,
                clipboard: None,
                dragging: false,
                clock: self.clock,
                click_count: 1,
            };
            let effects = {
                let Some(node) = self.store.node_mut(id) else {
                    continue;
                };
                let Node {
                    data,
                    layout_style,
                    visual,
                    layout,
                    state,
                    ..
                } = node;
                let style = crate::dom::StyleRef {
                    layout: &*layout_style,
                    visual: &*visual,
                };
                let ctx = behavior::PrimitiveCtx::new(id, widget, data, style, layout, &env);
                behavior::tick(&ctx, state, dt)
            };
            ticks += 1;
            let wake = Wake::fold(effects.iter().map(Effect::wake));
            if wake == Wake::Never {
                self.active_ticks.remove(&id);
            } else {
                next_wake = next_wake.merge(wake);
            }
            self.apply_effects(&effects, id, report);
        }
        if !self.active_ticks.is_empty() && next_wake == Wake::Never {
            next_wake = Wake::Now;
        }
        // 不能被 tick 的结果覆盖掉事件阶段产出的唤醒（例如动画延时）。
        self.wake = self.wake.merge(next_wake);
        ticks
    }

    fn make_env(&self, target: Element, kind: &RawEventKind) -> FrameEnv {
        FrameEnv {
            scroll_extent: self.store.get(target).map(scroll_extent_of),
            clipboard: self.frame_clipboard.clone(),
            dragging: self.capture == Some(target) && matches!(kind, RawEventKind::PointerMove { .. }),
            clock: self.clock,
            click_count: match self.last_click {
                Some((last, _)) if last == target => self.clicks,
                _ => 1,
            },
        }
    }

    fn scrollbar_at(&self, hit: Option<Element>) -> Option<Element> {
        input::scrollbar_at(&self.store, self.pointer, hit)
    }

    /// 连击判定：同一实体、间隔不超过判定窗口时累加，上限 3。
    /// 登记一次按下：连击计数只给原语行为用（`Env::click_count`）。
    fn register_click(&mut self, target: Element) {
        let next = match self.last_click {
            Some((last, at)) if last == target && self.clock - at <= MULTI_CLICK_SECONDS => (self.clicks + 1).min(3),
            _ => 1,
        };
        self.last_click = Some((target, self.clock));
        self.clicks = next;
    }

    /// 命中实体所属的 Widget：归属在核对声明时已写进实体，直接读。
    fn widget_for(&self, target: Element) -> Option<WidgetId> {
        self.store.owner_of(target)
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new(800, 600)
    }
}
