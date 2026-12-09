//! 事件与命令的纯值描述：不引用上层队列、VM 或回调类型。

use std::sync::Arc;

use super::handle::Element;
use crate::id::WidgetId;

/// 逻辑键名：Escape（浮层关闭）。
pub const KEY_ESCAPE: &str = "Escape";
/// 逻辑键名：Tab（焦点遍历）。
pub const KEY_TAB: &str = "Tab";

/// 辅助鼠标按键（中键 / 前进 / 后退）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuxButton {
    /// 中键。
    Middle,
    /// 侧键：后退。
    Back,
    /// 侧键：前进。
    Forward,
}

/// 平台事件的原始种类（未解释业务语义）。
#[derive(Debug, Clone, PartialEq)]
pub enum RawEventKind {
    /// 指针移动（逻辑坐标）。
    PointerMove {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针按下（带坐标，输入框用它定位光标）。
    PointerDown {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针抬起。
    PointerUp {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针离开先前命中的实体（移向兄弟节点、移出内容区或被遮罩拦住）。
    ///
    /// 悬停是实体状态，必须由改变命中的一方直接报告，不能让绘制层从“当前命中”
    /// 反推谁该归位；否则离开的节点会永远停在 `Hovered`。
    PointerLeave,
    /// 次键（右键）按下。
    ///
    /// 与主键分开：右键不推进交互态、不改焦点、不参与拖拽捕获，只在抬起且落点
    /// 与按下一致时产出一条 [`RawCommand::ContextClick`]。
    SecondaryDown {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 次键（右键）抬起。
    SecondaryUp {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 辅助按键（中键 / 前进 / 后退）按下。
    AuxDown {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
        /// 具体按键。
        button: AuxButton,
    },
    /// 辅助按键抬起。
    AuxUp {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
        /// 具体按键。
        button: AuxButton,
    },
    /// 滚轮 / 触控板增量（正 = 内容上移 / 左移）。
    Wheel {
        /// 水平逻辑像素增量。
        delta_x: f64,
        /// 垂直逻辑像素增量。
        delta_y: f64,
    },
    /// 按键。
    KeyPress {
        /// 逻辑键名。
        name: Arc<str>,
        /// 可打印文本。
        text: Option<Arc<str>>,
        /// Ctrl 是否按下。
        ctrl: bool,
        /// Shift 是否按下。
        shift: bool,
    },
    /// IME 组合区更新。
    ImePreedit {
        /// 组合串。
        text: Arc<str>,
        /// 组合串内光标范围。
        cursor: Option<(usize, usize)>,
    },
    /// IME 提交。
    ImeCommit {
        /// 提交文本。
        text: Arc<str>,
    },
    /// IME 取消。
    ImeCancel,
    /// 语义编辑动作（右键菜单 / 工具栏等非键盘入口）。
    Edit(EditAction),
    /// 获得焦点。
    Focus,
    /// 失去焦点。
    Blur,
}

/// Widget 可见的指针按键。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    /// 主键。
    Primary,
    /// 次键（右键）。
    Secondary,
    /// 辅助键（中键 / 前进 / 后退）。
    Aux(AuxButton),
}

/// 投递给 Widget 的节点级事件。
///
/// 与 [`RawCommand`] 的区别：事件是输入事实，可沿 DOM 祖先链冒泡并可被处理；
/// 命令是原语/运行时已经确认的业务事实，单跳投递给目标 Widget。
#[derive(Debug, Clone, PartialEq)]
pub struct UiEvent {
    /// 事件事实。
    pub kind: UiEventKind,
    /// 命中的节点（复合控件按它认领具体子项）。
    pub target: Element,
}

impl UiEvent {
    /// 构造一个事件。
    #[must_use]
    pub fn new(kind: UiEventKind, target: Element) -> Self {
        Self { kind, target }
    }
}

/// 节点级事件种类。
#[derive(Debug, Clone, PartialEq)]
pub enum UiEventKind {
    /// 指针进入节点命中区。
    PointerEnter {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针离开节点命中区。
    PointerLeave {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针在节点上按下。
    PointerDown {
        /// 按键。
        button: PointerButton,
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针在节点上抬起。
    PointerUp {
        /// 按键。
        button: PointerButton,
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 指针在节点上移动。
    PointerMove {
        /// 逻辑 x。
        x: f64,
        /// 逻辑 y。
        y: f64,
    },
    /// 滚轮增量。
    Wheel {
        /// 水平逻辑像素增量。
        delta_x: f64,
        /// 垂直逻辑像素增量。
        delta_y: f64,
    },
    /// 节点获得焦点。
    GotFocus,
    /// 节点失去焦点。
    LostFocus,
}

/// 事件沿祖先链继续，还是到此为止。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventFlow {
    /// 继续向父节点投递。
    Pass,
    /// 已处理，停止冒泡。
    Handled,
}

/// 编辑动作：与快捷键一一对应，供不经过键盘的入口（右键菜单 / 控件联动）复用同一套实现。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditAction {
    /// 用给定文本替换全部内容（数字输入的步进按钮等程序化赋值入口）。
    Replace(Arc<str>),
    /// 剪切选区。
    Cut,
    /// 复制选区。
    Copy,
    /// 粘贴剪贴板。
    Paste,
    /// 全选。
    SelectAll,
    /// 撤销。
    Undo,
    /// 重做。
    Redo,
}

impl RawEventKind {
    /// 事件种类标签（路由与调试用）。
    #[must_use]
    pub const fn tag(&self) -> &'static str {
        match self {
            Self::PointerMove { .. } => "PointerMove",
            Self::PointerDown { .. } => "PointerDown",
            Self::PointerUp { .. } => "PointerUp",
            Self::PointerLeave => "PointerLeave",
            Self::SecondaryDown { .. } => "SecondaryDown",
            Self::SecondaryUp { .. } => "SecondaryUp",
            Self::AuxDown { .. } => "AuxDown",
            Self::AuxUp { .. } => "AuxUp",
            Self::Wheel { .. } => "Wheel",
            Self::KeyPress { .. } => "KeyPress",
            Self::ImePreedit { .. } => "ImePreedit",
            Self::ImeCommit { .. } => "ImeCommit",
            Self::ImeCancel => "ImeCancel",
            Self::Edit(_) => "Edit",
            Self::Focus => "Focus",
            Self::Blur => "Blur",
        }
    }
}

/// 拖放负载（纯值，不携带平台对象或 `Any`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragPayload {
    /// 文本负载；业务可把它解释为 id、文件名或真实文本。
    Text(Arc<str>),
    /// URL 负载：拖拽 URL 字符串（浏览器地址、http(s) 链接等）。
    Url(Arc<str>),
    /// 内部节点引用：同控件或跨控件的节点 id 拖拽（Tree 移动、重排等）。
    NodeId(WidgetId),
    /// 文件路径：平台层接文件拖入时使用；路径字符串由平台层提供。
    File(Arc<str>),
}

impl DragPayload {
    /// 构造文本负载。
    #[must_use]
    pub fn text(value: impl Into<Arc<str>>) -> Self {
        Self::Text(value.into())
    }

    /// 构造 URL 负载。
    #[must_use]
    pub fn url(value: impl Into<Arc<str>>) -> Self {
        Self::Url(value.into())
    }

    /// 构造节点 id 负载。
    #[must_use]
    pub fn node_id(value: WidgetId) -> Self {
        Self::NodeId(value)
    }

    /// 构造文件路径负载。
    #[must_use]
    pub fn file(value: impl Into<Arc<str>>) -> Self {
        Self::File(value.into())
    }
}

/// 上报给 Widget 的语义命令。原语只描述事实，业务解释在 Widget。
#[derive(Debug, Clone, PartialEq)]
pub enum RawCommand {
    /// 点击。
    Click {
        /// 目标 Widget。
        target: WidgetId,
        /// 被点中的节点。
        ///
        /// 复合控件（选项组、列表）用它反查是哪一行被点了，不必为每一行单独挂
        /// Widget。`None` 表示调用方不关心具体节点（"整块可点"的场合）。
        key: Option<Element>,
        /// 连击次数：1 = 单击，上限 3（判定窗口由 Runtime 持有）。
        ///
        /// 同一实体在窗口内连续按下才累加，换实体或超时即重置为 1。
        /// 需要双击语义的控件直接读它，不要自建计时器。
        clicks: u8,
    },
    /// 次键（右键）点击：按下与抬起落在同一实体才算一次。
    ///
    /// `key` 与 [`RawCommand::Click`] 同义：复合控件靠它区分自己声明的哪一行。
    /// 控件可以据此打开上下文菜单，也可以直接忽略。
    ContextClick {
        /// 目标 Widget。
        target: WidgetId,
        /// 被点中的声明节点 key。
        key: Element,
        /// 抬起时的指针逻辑坐标（右键菜单按它定位）。
        x: f64,
        y: f64,
    },
    /// 辅助按键点击：按下与抬起落在同一实体、同一按键才算一次。
    AuxClick {
        /// 目标 Widget。
        target: WidgetId,
        /// 被点中的声明节点 key。
        key: Element,
        /// 具体按键。
        button: AuxButton,
    },
    /// 滚动。
    ///
    /// 滚动容器在偏移真正变化时上报（滚轮 / 拖拽 / 惯性都算），用于虚拟列表
    /// 按当前偏移裁剪可见行。`offset` 是变化后的绝对偏移，`delta` 是本次增量。
    Scroll {
        /// 目标 Widget。
        target: WidgetId,
        /// 增量。
        delta: f64,
        /// 变化后的绝对偏移（像素）。
        offset: f64,
    },
    /// 输入内容变化（默认 uncontrolled 下由 Widget 按需订阅）。
    TextChanged {
        /// 目标 Widget。
        target: WidgetId,
        /// 产生变化的**声明节点** key。
        ///
        /// 同一页面的两个输入框产生的命令只靠 `target` 无法区分，
        /// 业务按这个 key 认领（与 [`RawCommand::Click`] 的 `key` 同一套身份）。
        key: Element,
        /// 当前文本。
        value: Arc<str>,
    },
    /// 滑块的值变化（拖动 / 点击轨道都会上报）。
    SliderChanged {
        /// 目标 Widget。
        target: WidgetId,
        /// 产生变化的**声明节点** key。
        key: Element,
        /// 当前值。
        value: f64,
    },
    /// 拖动开始：指针移动超过阈值后由 Runtime 发给源 Widget。
    DragStart {
        /// 源 Widget。
        target: WidgetId,
        /// 被拖动的声明节点 key。
        key: Element,
        /// 拖动负载。
        payload: DragPayload,
        /// 按下时的指针 x（逻辑像素）：文本选择等需要精确起点的业务用它。
        start_x: f64,
        /// 按下时的指针 y（逻辑像素）。
        start_y: f64,
        /// 当前指针 x（逻辑像素）。
        x: f64,
        /// 当前指针 y（逻辑像素）。
        y: f64,
    },
    /// 拖动进行中；事件仍被源实体捕获，命令发给源 Widget 供绘制预览。
    DragMove {
        /// 源 Widget。
        target: WidgetId,
        /// 被拖动的声明节点 key。
        key: Element,
        /// 当前指针 x（逻辑像素）。
        x: f64,
        /// 当前指针 y（逻辑像素）。
        y: f64,
    },
    /// 拖动结束；无论是否投放都会发给源 Widget。
    DragEnd {
        /// 源 Widget。
        target: WidgetId,
        /// 被拖动的声明节点 key。
        key: Element,
        /// 是否成功投放。
        dropped: bool,
        /// 当前指针 x（逻辑像素）。
        x: f64,
        /// 当前指针 y（逻辑像素）。
        y: f64,
    },
    /// 投放：Runtime 在落点 Widget 接受负载时发出。
    Drop {
        /// 落点 Widget。
        target: WidgetId,
        /// 落点声明节点 key。
        key: Element,
        /// 源 Widget。
        source: WidgetId,
        /// 源声明节点 key。
        source_key: Element,
        /// 拖动负载。
        payload: DragPayload,
        /// 当前指针 x（逻辑像素）。
        x: f64,
        /// 当前指针 y（逻辑像素）。
        y: f64,
    },
    /// Widget 定时器到期。
    ///
    /// `tag` 由请求方自定义，用来区分同一 Widget 上的多个定时行为。
    Timer {
        /// 目标 Widget。
        target: WidgetId,
        /// 请求时给定的标签。
        tag: u64,
    },
    /// 被动键盘捕获面收到的原始按键（终端 / 游戏画布）。
    ///
    /// 由 [`crate::runtime::Runtime::key`] 在焦点是被动捕获输入面时发出，
    /// 不经过原语编辑模型，文本与修饰键原样交给归属 Widget。
    Key {
        /// 目标 Widget。
        target: WidgetId,
        /// winit 逻辑键名（`Enter` / `ArrowUp` / `a` …）。
        name: Arc<str>,
        /// 可打印字符（IME 提交时复用本字段，名字为 `"Ime"`）。
        text: Option<Arc<str>>,
        ctrl: bool,
        shift: bool,
        alt: bool,
    },
    /// 被动键盘捕获面收到的滚轮增量（逻辑像素，正 = 内容上移）。
    Wheel {
        /// 目标 Widget。
        target: WidgetId,
        /// 水平逻辑像素增量。
        delta_x: f64,
        /// 垂直逻辑像素增量。
        delta_y: f64,
    },
    /// 浮层请求关闭（Esc / 点浮层外部）。
    ///
    /// 框架只报告事实，`key` 是浮层自己的声明 key；是否真的关闭由声明它的
    /// Widget 决定（可能要弹确认框，也可能根本不消费这条命令）。
    OverlayDismiss {
        /// 声明该浮层的 Widget。
        target: WidgetId,
        /// 浮层 key。
        key: Element,
    },
}

impl RawCommand {
    /// 命令的初始落点（路由起点）。
    #[must_use]
    pub fn target(&self) -> WidgetId {
        match self {
            Self::Click { target, .. }
            | Self::ContextClick { target, .. }
            | Self::AuxClick { target, .. }
            | Self::Scroll { target, .. }
            | Self::TextChanged { target, .. }
            | Self::SliderChanged { target, .. }
            | Self::DragStart { target, .. }
            | Self::DragMove { target, .. }
            | Self::DragEnd { target, .. }
            | Self::Drop { target, .. }
            | Self::Timer { target, .. }
            | Self::Key { target, .. }
            | Self::Wheel { target, .. }
            | Self::OverlayDismiss { target, .. } => *target,
        }
    }

    /// 命令携带的声明节点 key。
    ///
    /// 没有节点 key 的变体（滚动 / 定时器 / 按键 / 滚轮 / 浮层关闭）返回 `None`；
    /// 多视图宿主据此判断命令属于哪一块 DOM 子树（`Ctx::belongs_to`）。
    #[must_use]
    pub fn key(&self) -> Option<Element> {
        match self {
            Self::Click { key, .. } => *key,
            Self::ContextClick { key, .. }
            | Self::AuxClick { key, .. }
            | Self::TextChanged { key, .. }
            | Self::SliderChanged { key, .. }
            | Self::DragStart { key, .. }
            | Self::DragMove { key, .. }
            | Self::DragEnd { key, .. }
            | Self::Drop { key, .. } => Some(*key),
            Self::Scroll { .. }
            | Self::Timer { .. }
            | Self::Key { .. }
            | Self::Wheel { .. }
            | Self::OverlayDismiss { .. } => None,
        }
    }

    /// 换一个投递目标：路由把手柄解析成子组件后用它重定向。
    ///
    /// 只改 `target`，其余字段原样保留；没有 `target` 的变体（目前没有）会原样返回。
    #[must_use]
    pub fn with_target(self, id: WidgetId) -> Self {
        match self {
            Self::Click { key, clicks, .. } => Self::Click {
                target: id,
                key,
                clicks,
            },
            Self::ContextClick { key, x, y, .. } => Self::ContextClick { target: id, key, x, y },
            Self::AuxClick { key, button, .. } => Self::AuxClick {
                target: id,
                key,
                button,
            },
            Self::Scroll { delta, offset, .. } => Self::Scroll {
                target: id,
                delta,
                offset,
            },
            Self::TextChanged { key, value, .. } => Self::TextChanged { target: id, key, value },
            Self::SliderChanged { key, value, .. } => Self::SliderChanged { target: id, key, value },
            Self::DragStart {
                key,
                payload,
                start_x,
                start_y,
                x,
                y,
                ..
            } => Self::DragStart {
                target: id,
                key,
                payload,
                start_x,
                start_y,
                x,
                y,
            },
            Self::DragMove { key, x, y, .. } => Self::DragMove { target: id, key, x, y },
            Self::DragEnd { key, dropped, x, y, .. } => Self::DragEnd {
                target: id,
                key,
                dropped,
                x,
                y,
            },
            Self::Drop {
                key,
                source,
                source_key,
                payload,
                x,
                y,
                ..
            } => Self::Drop {
                target: id,
                key,
                source,
                source_key,
                payload,
                x,
                y,
            },
            Self::Timer { tag, .. } => Self::Timer { target: id, tag },
            Self::Key {
                name,
                text,
                ctrl,
                shift,
                alt,
                ..
            } => Self::Key {
                target: id,
                name,
                text,
                ctrl,
                shift,
                alt,
            },
            Self::Wheel { delta_x, delta_y, .. } => Self::Wheel {
                target: id,
                delta_x,
                delta_y,
            },
            Self::OverlayDismiss { key, .. } => Self::OverlayDismiss { target: id, key },
        }
    }

    /// 构造一条浮层关闭请求。
    #[must_use]
    pub fn overlay_dismiss(target: WidgetId, key: Element) -> Self {
        Self::OverlayDismiss { target, key }
    }
}
