//! 窗口概念：跨平台的窗口意图、身份与 opener。
//!
//! 平台层（winit）已经是一窗口一份 `Runtime` / `Host`，但"打开什么窗口"此前只能由
//! 全局 `AppHandler` 决定。这里把窗口意图提升为一等概念：
//!
//! - [`WindowOptions`] 随请求携带一个 **UI 工厂**（`Fn(&mut Runtime, &dyn WindowLauncher)`），
//!   所以子窗口自带界面，不需要全局 kind 注册表，多开同一个子窗口也天然成立；
//! - [`WindowTicket`] 是打开请求的句柄，`WindowOpener::open` 立即返回它，父窗口可以
//!   在拿到真实 `WindowId` 之前就关闭子窗口；
//! - [`WindowLauncher`] 是 opener 的抽象，离屏测试用 [`NoLauncher`]，不需要事件循环。
//!
//! 这一层**不依赖 winit**：`--no-default-features` 下依然可用。

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::runtime::Runtime;

/// 打开请求的身份；平台在真正建窗后把它映射到 `WindowId`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowTicket(u64);

impl WindowTicket {
    /// 分配一个进程内唯一的票据。
    #[must_use]
    pub fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// 原始数值（诊断 / 日志用）。
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// 子窗口的界面工厂：在新窗口的 `Runtime` 上 `mount`。
///
/// 拿到的是**拥有的** launcher，工厂可以直接把它交给子窗口的 `{Vm}App`。
pub type WindowBuilder = Arc<dyn Fn(&mut Runtime, Arc<dyn WindowLauncher>) + Send + Sync>;

/// 窗口参数（逻辑像素）。
pub struct WindowOptions {
    /// 标题。
    pub title: String,
    /// 逻辑宽。
    pub width: u32,
    /// 逻辑高。
    pub height: u32,
    /// 该窗口的界面工厂；`None` 表示交给全局 `AppHandler::build_ui`。
    pub builder: Option<WindowBuilder>,
    /// 平台内部：窗口存活标志。`WindowSlot` 借它发现"用户点 X 关掉了窗口"。
    ///
    /// 父槽在 `open` 时创建并写 true，平台在真正移除窗口时写 false。
    /// 这样 `WindowSlot::is_open()` 不需要查询事件循环线程就能自愈。
    #[doc(hidden)]
    pub alive: Option<Arc<AtomicBool>>,
}

impl fmt::Debug for WindowOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WindowOptions")
            .field("title", &self.title)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("builder", &self.builder.as_ref().map(|_| "..."))
            .field("alive", &self.alive.as_ref().map(|flag| flag.load(Ordering::Relaxed)))
            .finish()
    }
}

impl Clone for WindowOptions {
    fn clone(&self) -> Self {
        Self {
            title: self.title.clone(),
            width: self.width,
            height: self.height,
            builder: self.builder.clone(),
            alive: self.alive.clone(),
        }
    }
}

impl WindowOptions {
    /// 默认 640×480，没有工厂。
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: 640,
            height: 480,
            builder: None,
            alive: None,
        }
    }

    /// 指定逻辑尺寸。
    #[must_use]
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// 指定该窗口自己的界面工厂。
    #[must_use]
    pub fn with_builder<F>(mut self, builder: F) -> Self
    where
        F: Fn(&mut Runtime, Arc<dyn WindowLauncher>) + Send + Sync + 'static,
    {
        self.builder = Some(Arc::new(builder));
        self
    }
}

/// 打开 / 关闭窗口的抽象（opener 的最小契约）。
///
/// 任何线程都可持有它；真正的建窗 / 关窗由平台在事件循环线程完成。
pub trait WindowLauncher: Send + Sync {
    /// 请求打开一个窗口，立即返回请求句柄。
    fn open(&self, options: WindowOptions) -> WindowTicket;

    /// 按打开请求句柄关闭窗口（窗口尚未建好时平台会等它建好后关）。
    fn close(&self, ticket: WindowTicket);
}

/// 生成代码用的窗口槽：记住"这个 `<Window>` 当前是否打开"。
#[derive(Debug, Default)]
pub struct WindowSlot {
    ticket: Option<WindowTicket>,
    alive: Option<Arc<AtomicBool>>,
}

impl WindowSlot {
    /// 空槽。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            ticket: None,
            alive: None,
        }
    }

    /// 当前是否真的还开着。
    ///
    /// 用户点窗口的 X 时平台会把共享标志写成 false，所以这里会自愈：
    /// 父 VM 不必收到跨窗口事件，下一次 `flush` / `apply_all` 就能重新打开。
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.ticket.is_some() && self.alive.as_ref().is_none_or(|flag| flag.load(Ordering::Relaxed))
    }

    /// 当前打开请求的句柄。
    #[must_use]
    pub const fn ticket(&self) -> Option<WindowTicket> {
        self.ticket
    }

    /// 取走一次"外部关闭"事件（点窗口 X / 平台关窗），没有则返回 false。
    ///
    /// 生成代码用它把关闭事实写回 VM（`closed` 绑定）并触发 `on-close` 动作，
    /// 所以业务侧不需要自己轮询窗口状态。
    pub fn take_external_close(&mut self) -> bool {
        if self.ticket.is_some() && !self.is_open() {
            self.ticket = None;
            self.alive = None;
            true
        } else {
            false
        }
    }

    /// 请求打开；槽已有句柄时不会重复打开。
    pub fn open(&mut self, launcher: &dyn WindowLauncher, mut options: WindowOptions) {
        // 外部（点 X）关掉的窗口：先回收旧票据，否则下一次 open 会被误判为重复。
        if !self.is_open() {
            self.ticket = None;
            self.alive = None;
        }
        if self.ticket.is_none() {
            let alive = Arc::new(AtomicBool::new(true));
            options.alive = Some(Arc::clone(&alive));
            self.ticket = Some(launcher.open(options));
            self.alive = Some(alive);
        }
    }

    /// 请求关闭；重复关闭是 no-op。
    pub fn close(&mut self, launcher: &dyn WindowLauncher) {
        if !self.is_open() {
            // 外部已经关掉了：只回收票据，别再投递一次关闭请求。
            self.ticket = None;
            self.alive = None;
            return;
        }
        if let Some(alive) = self.alive.take() {
            alive.store(false, Ordering::Relaxed);
        }
        if let Some(ticket) = self.ticket.take() {
            launcher.close(ticket);
        }
    }
}

/// 一个"窗口类"：由宏为 `#[view_model(..., ui)]` 生成。
///
/// `build_ui(self, ...)` 消费自身，因此窗口 VM 不需要 `Clone`；同一个 `WindowApp`
/// 每次 `open` 都会产生一份新的 VM 与视图。平台层用一个通用适配器把它接进 `AppHandler`。
pub trait WindowApp: 'static {
    /// 该窗口的组件类型（生成的 `{Vm}Ui`）。
    type Ui: crate::widget::Component;

    /// 默认窗口参数。
    fn options(&self) -> WindowOptions;

    /// 在新窗口的 `Runtime` 上建界面。
    fn build_ui(self, launcher: Arc<dyn WindowLauncher>) -> Self::Ui;
}

/// 离屏测试用的 launcher：只记录请求，不创建任何窗口。
#[derive(Debug, Default)]
pub struct NoLauncher {
    opened: std::sync::Mutex<Vec<WindowOptions>>,
    closed: std::sync::Mutex<Vec<WindowTicket>>,
}

impl NoLauncher {
    /// 空实现。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 已经收到的打开请求（顺序即调用顺序）。
    #[must_use]
    pub fn opened(&self) -> Vec<WindowOptions> {
        self.opened.lock().expect("锁未投毒").clone()
    }

    /// 已经收到的关闭请求。
    #[must_use]
    pub fn closed(&self) -> Vec<WindowTicket> {
        self.closed.lock().expect("锁未投毒").clone()
    }
}

impl WindowLauncher for NoLauncher {
    fn open(&self, options: WindowOptions) -> WindowTicket {
        self.opened.lock().expect("锁未投毒").push(options);
        WindowTicket::next()
    }

    fn close(&self, ticket: WindowTicket) {
        self.closed.lock().expect("锁未投毒").push(ticket);
    }
}

/// 启动一个窗口应用（需要 winit feature）。
#[cfg(feature = "winit")]
pub use crate::platform::winit::run_app;

/// 没有窗口后端时的启动结果。
#[cfg(not(feature = "winit"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoPlatform;

#[cfg(not(feature = "winit"))]
impl fmt::Display for NoPlatform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("当前构建没有启用 winit 窗口后端，无法启动窗口应用")
    }
}

#[cfg(not(feature = "winit"))]
impl std::error::Error for NoPlatform {}

/// 无窗口后端时的启动入口：返回 [`NoPlatform`]。
#[cfg(not(feature = "winit"))]
pub fn run_app<A: WindowApp>(_app: A) -> Result<(), NoPlatform> {
    Err(NoPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_opens_once_and_closes_once() {
        let launcher = NoLauncher::new();
        let mut slot = WindowSlot::new();
        assert!(!slot.is_open());

        slot.open(&launcher, WindowOptions::new("child").size(320, 240));
        let ticket = slot.ticket().expect("已打开");
        slot.open(&launcher, WindowOptions::new("child"));
        assert_eq!(launcher.opened().len(), 1, "重复 open 不该开第二个窗口");

        slot.close(&launcher);
        slot.close(&launcher);
        assert_eq!(launcher.closed(), vec![ticket]);
        assert!(!slot.is_open());
    }

    #[test]
    fn builder_travels_with_the_options() {
        let calls = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&calls);
        let options = WindowOptions::new("child").with_builder(move |runtime, _launcher| {
            seen.fetch_add(1, Ordering::Relaxed);
            let _ = runtime;
        });
        let cloned = options.clone();
        let launcher: Arc<dyn WindowLauncher> = Arc::new(NoLauncher::new());
        (cloned.builder.expect("工厂存在"))(&mut Runtime::new(80, 60), launcher);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
