//! winit + softbuffer 窗口宿主（多窗口，`winit` feature）。
//!
//! 每个窗口一份 `Runtime` / `Host`；窗口的创建与关闭通过 user event 回到事件循环线程。
//! 事件翻译只发生在这一层：`dom` / `scene` 都不认识 winit 类型。
//! 帧调度分两类：`frame_delay() == Some(0.0)`（动画/惯性）在重画回调里立刻再排一帧；
//! `Some(remaining)`（未来的定时唤醒）在 `about_to_wait` 里按到期时刻 `WaitUntil`。
//!
//! IME 默认关闭（否则方向键/回车会被输入法吃掉），只在聚焦输入框时打开，
//! 候选窗锚点跟随输入框矩形。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ::winit::application::ApplicationHandler;
use ::winit::event::{DeviceEvent, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use ::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use ::winit::keyboard::{Key, ModifiersState, NamedKey};
use ::winit::window::{CursorIcon, Window, WindowAttributes};
use softbuffer::{Context, Surface};

use crate::dom::{AuxButton, Cursor, KEY_ESCAPE, KEY_TAB};
use crate::geom::{Rect, to_physical};
use crate::runtime::{PlatformHost, Runtime};
use crate::scene::FrameBuffer;
use crate::window::{WindowApp, WindowLauncher, WindowTicket};

/// 窗口参数定义在跨平台层（`--no-default-features` 下也能用）。
pub use crate::window::WindowOptions;
pub use ::winit::window::WindowId;

/// 事件循环的用户事件：只传递窗口意图，不携带 Widget 状态。
#[derive(Debug)]
enum UserEvent {
    /// 新建一个窗口（票据由 opener 在投稿时分配，父窗口可立即持有）。
    Open {
        options: WindowOptions,
        ticket: WindowTicket,
    },
    /// 关闭指定窗口。
    Close(WindowId),
    /// 按打开请求关闭（窗口可能还没建好）。
    CloseTicket(WindowTicket),
    /// 外部线程请求某个窗口重画（后台数据到达时用）。
    Redraw(WindowId),
}

/// 多窗口句柄：可在任意线程克隆，真正的建窗/关窗只在事件循环线程完成。
#[derive(Clone)]
pub struct WindowOpener {
    proxy: EventLoopProxy<UserEvent>,
}

impl WindowOpener {
    /// 请求打开一个新窗口，立即返回请求票据。
    ///
    /// 有 `builder` 时走该窗口自己的工厂，否则走全局 `AppHandler::build_ui`。
    pub fn open(&self, options: WindowOptions) -> WindowTicket {
        let ticket = WindowTicket::next();
        let _ = self.proxy.send_event(UserEvent::Open { options, ticket });
        ticket
    }

    /// 请求关闭指定窗口；与 `CloseRequested` 走同一条移除路径。
    pub fn close(&self, id: WindowId) {
        let _ = self.proxy.send_event(UserEvent::Close(id));
    }

    /// 按打开请求票据关闭窗口（子窗口可能还没建好）。
    pub fn close_ticket(&self, ticket: WindowTicket) {
        let _ = self.proxy.send_event(UserEvent::CloseTicket(ticket));
    }

    /// 从任意线程请求指定窗口重画。
    ///
    /// **只触发一次重绘，不会重建声明**：异步数据如果改变了声明字段（文本、宽高、
    /// 结构），光调它不会上屏，还要在 `on_frame` 里 `ctx.invalidate()`；只是像素内容
    /// 变了（`Runtime::set_background_image`）才不需要重建声明。
    pub fn redraw(&self, id: WindowId) {
        let _ = self.proxy.send_event(UserEvent::Redraw(id));
    }
}

impl WindowLauncher for WindowOpener {
    fn open(&self, options: WindowOptions) -> WindowTicket {
        WindowOpener::open(self, options)
    }

    fn close(&self, ticket: WindowTicket) {
        self.close_ticket(ticket);
    }
}

/// 每次回调带上的窗口上下文：业务只认识 id、`Runtime` 与 opener。
pub struct WindowContext<'a> {
    /// 当前窗口 id（区分多窗口实例）。
    pub id: WindowId,
    /// 当前窗口的 UI 状态机。
    pub runtime: &'a mut Runtime,
    /// 打开 / 关闭其它窗口的句柄。
    pub opener: &'a WindowOpener,
    /// 打开这个窗口时的参数（标题 / 尺寸 / 自带工厂）。
    pub options: &'a WindowOptions,
    /// 当前窗口句柄（只用于 [`WindowContext::set_title`] 这类宿主能力，不外泄 winit 类型）。
    window: &'a Arc<Window>,
    /// 宿主能力（剪贴板 / 指针 / IME）。
    host: &'a mut dyn crate::runtime::PlatformHost,
    /// 宿主级下一次唤醒时刻（`wake_in` 写入；平台调度与 Widget 定时器取更早者）。
    wake: &'a mut Option<Instant>,
}

impl WindowContext<'_> {
    /// 用窗口自带的界面工厂构建 UI（子窗口路径）。
    pub fn run_builder(&mut self, builder: &crate::window::WindowBuilder) {
        let launcher: Arc<dyn WindowLauncher> = Arc::new((*self.opener).clone());
        builder(self.runtime, launcher);
    }
}

impl WindowContext<'_> {
    /// 读取系统剪贴板（终端复制 / 粘贴等宿主业务直接使用）。
    #[must_use]
    pub fn clipboard(&self) -> Option<String> {
        self.host.clipboard()
    }

    /// 写入系统剪贴板。
    pub fn set_clipboard(&mut self, text: &str) {
        self.host.set_clipboard(text);
    }
}

impl WindowContext<'_> {
    /// 修改窗口标题（终端同步远程标题、编辑器显示文件名等）。
    ///
    /// 平台层会转成 `WM_SETTEXT`；同一标题重复设置由调用方缓存，避免每帧调一次。
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// 请求 `delay_seconds` 后自动重绘一帧（宿主级定时帧）。
    ///
    /// 与 `Widget::wake_in` 的分工：这条服务宿主自己驱动的内容（终端光标闪烁、
    /// 状态栏时钟、后台任务进度），不经过 Widget 与命令路由。重复调用覆盖上一次；
    /// 到期后平台会重绘一次，`on_frame` 里需要再次设置下一次。
    pub fn wake_in(&mut self, delay_seconds: f64) {
        let delay = delay_seconds.max(0.0);
        *self.wake = Some(Instant::now() + Duration::from_secs_f64(delay));
    }
}

impl WindowContext<'_> {
    /// 请求下一帧重绘（历史宿主 API）。
    ///
    /// 保留式 Widget 经 `Ctx` 写入 DOM 时已在写入点直接上报失效，因此这里无需
    /// 再做任何事；宿主只要走组件写入链就不必调用它。直接改像素内容请用
    /// `Runtime::set_background_image`（它自己登记整窗损伤）。
    pub fn invalidate(&mut self) {
        // 保留式 Widget 的写入本来就立即上报失效，这里留空以保持宿主 API 稳定。
    }
}

/// 应用钩子：构建界面，必要时在每帧前消费状态。
pub trait AppHandler: 'static {
    /// 构建该窗口的界面。
    fn build_ui(&mut self, ctx: &mut WindowContext<'_>);

    /// 每帧渲染前调用（默认不做任何事）。
    ///
    /// 这里是宿主消费外部数据（网络 / 后台线程）的位置。把结果写回组件状态后，
    /// 组件在 `sync` / 命令里经 `Ctx` 改 DOM 会自动登记失效；仅改变像素内容时用
    /// `Runtime::set_background_image`（它自己登记整窗重绘）。
    fn on_frame(&mut self, _ctx: &mut WindowContext<'_>) {}

    /// 窗口尺寸确定或变化后调用（建窗后也会收到一次初始尺寸）。
    ///
    /// `viewport` 是逻辑视口尺寸，与 `Runtime::viewport()` 同一份值。宿主据此
    /// 调整自绘内容的像素尺寸 / 终端网格，不必在 `on_frame` 里比较上一帧视口快照。
    fn on_resize(&mut self, _ctx: &mut WindowContext<'_>, _viewport: crate::geom::Size) {}

    /// 新窗口声明建好后调用一次（默认不做任何事）。
    fn window_opened(&mut self, _ctx: &mut WindowContext<'_>) {}
}

impl<F> AppHandler for F
where
    F: FnMut(&mut Runtime) + 'static,
{
    fn build_ui(&mut self, ctx: &mut WindowContext<'_>) {
        (self)(ctx.runtime);
    }
}

/// `PlatformHost` 的窗口实现：把整帧像素写进 softbuffer 后 present。
pub struct Host {
    /// 窗口句柄。
    pub window: Arc<Window>,
    /// 必须比 surface 活得久；字段顺序保证先丢 surface。
    _context: Context<Arc<Window>>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    last_cursor: Cursor,
    presents: usize,
    scale: f64,
    ime_allowed: bool,
}

impl Host {
    /// 为窗口建宿主。
    pub fn new(window: Arc<Window>, scale: f64) -> Self {
        let context = Context::new(window.clone()).expect("softbuffer context");
        let surface = Surface::new(&context, window.clone()).expect("softbuffer surface");
        Self {
            window,
            _context: context,
            surface,
            last_cursor: Cursor::Default,
            presents: 0,
            scale: scale.max(0.01),
            ime_allowed: true,
        }
    }

    /// 累计上屏次数。
    #[must_use]
    pub fn present_count(&self) -> usize {
        self.presents
    }

    /// DPI 缩放。
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// 更新 DPI 缩放（窗口被拖到不同缩放的显示器时调用）。
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.01);
    }

    /// 请求重绘本窗口。
    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }
}

/// 把非预乘 RGBA8 转成 softbuffer 的 `0x00RRGGBB`。
///
/// `partial = true` 时只写 `region` 覆盖的像素——仅在 softbuffer 保证缓冲内容等于
/// 上一帧（`age() == 1`）时才安全；否则必须整帧写，避免双缓冲的后备帧内容过期。
fn write_pixels(dst: &mut [u32], src: &[u8], width: usize, region: Rect, partial: bool) {
    let pixels = src.as_chunks::<4>().0;
    let convert = |index: usize| {
        let rgba = &pixels[index];
        (u32::from(rgba[0]) << 16) | (u32::from(rgba[1]) << 8) | u32::from(rgba[2])
    };

    if !partial {
        for (index, pixel) in dst.iter_mut().enumerate() {
            *pixel = convert(index);
        }
        return;
    }

    let (x0, x1) = (
        (region.min_x().max(0.0) as usize).min(width),
        (region.max_x().max(0.0).ceil() as usize).min(width),
    );
    let height = dst.len() / width;
    let (y0, y1) = (
        (region.min_y().max(0.0) as usize).min(height),
        (region.max_y().max(0.0).ceil() as usize).min(height),
    );
    for y in y0..y1 {
        for x in x0..x1 {
            let index = y * width + x;
            dst[index] = convert(index);
        }
    }
}

impl PlatformHost for Host {
    fn present(&mut self, frame: &FrameBuffer, region: Rect) {
        let (width, height) = (frame.width(), frame.height());
        if width == 0 || height == 0 {
            return;
        }
        if self
            .surface
            .resize(width.try_into().unwrap(), height.try_into().unwrap())
            .is_err()
        {
            return;
        }
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return;
        };
        // age == 1 表示这块缓冲就是上一帧，可以只改损伤像素；age == 0 / 2+
        // 的内容不等于上一帧，必须整帧写入，否则未损伤区域会显示更旧的画面。
        let matches_last_frame = buffer.age() == 1;
        write_pixels(&mut buffer, frame.pixels(), width as usize, region, matches_last_frame);
        let _ = buffer.present();
        self.presents += 1;
    }

    fn set_cursor(&mut self, cursor: Cursor) {
        if cursor == self.last_cursor {
            return;
        }
        self.last_cursor = cursor;
        self.window.set_cursor(cursor_icon(cursor));
    }

    fn clipboard(&self) -> Option<String> {
        clipboard_get()
    }

    fn set_clipboard(&mut self, text: &str) {
        clipboard_set(text);
    }

    fn set_ime_allowed(&mut self, allowed: bool) {
        if allowed == self.ime_allowed {
            return;
        }
        self.ime_allowed = allowed;
        self.window.set_ime_allowed(allowed);
    }

    fn set_ime_cursor_area(&mut self, rect: Rect) {
        let area = to_physical(rect, self.scale);
        let position = ::winit::dpi::PhysicalPosition::new(area.min_x() as i32, area.min_y() as i32);
        let size = ::winit::dpi::PhysicalSize::new(area.width().max(1.0) as u32, area.height().max(1.0) as u32);
        self.window.set_ime_cursor_area(position, size);
    }
}

#[cfg(feature = "clipboard")]
fn clipboard_get() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}

#[cfg(not(feature = "clipboard"))]
fn clipboard_get() -> Option<String> {
    None
}

#[cfg(feature = "clipboard")]
fn clipboard_set(text: &str) {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        let _ = clipboard.set_text(text.to_owned());
    }
}

#[cfg(not(feature = "clipboard"))]
fn clipboard_set(_text: &str) {}

fn cursor_icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Move => CursorIcon::Move,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::ResizeHorizontal => CursorIcon::EwResize,
        Cursor::ResizeVertical => CursorIcon::NsResize,
        Cursor::Grab => CursorIcon::Grab,
    }
}

/// winit 滚轮增量 → `Runtime::wheel` 的偏移增量（正 = 内容上移，露出下方内容）。
///
/// winit 的约定与运行时相反：`MouseScrollDelta` 的正值表示**内容向下移动**
/// （露出上方内容，也就是传统意义上的"向上滚"）。所以这里取负；Windows 的
/// 传统方向（滚轮向前 → 内容下移）因此能逐位对齐，触控板的像素增量同号。
fn scroll_delta(delta: MouseScrollDelta, scale: f64) -> (f64, f64) {
    match delta {
        // 行增量是逻辑像素：再除 scale 会让高 DPI 屏上的每行滚动变短。
        MouseScrollDelta::LineDelta(x, y) => (-f64::from(x) * 24.0, -f64::from(y) * 24.0),
        // 像素增量是物理像素：换算成逻辑坐标才与布局同一量纲。
        MouseScrollDelta::PixelDelta(position) => (-position.x / scale, -position.y / scale),
    }
}

/// winit 逻辑键 → Runtime 的键名 / 可打印文本。
pub fn translate_key(key: &Key) -> (String, Option<String>) {
    let named = |name: &str| (name.to_owned(), None);
    match key {
        Key::Named(NamedKey::Backspace) => named("Backspace"),
        Key::Named(NamedKey::Delete) => named("Delete"),
        Key::Named(NamedKey::ArrowLeft) => named("ArrowLeft"),
        Key::Named(NamedKey::ArrowRight) => named("ArrowRight"),
        Key::Named(NamedKey::Home) => named("Home"),
        Key::Named(NamedKey::End) => named("End"),
        Key::Named(NamedKey::Tab) => named(KEY_TAB),
        Key::Named(NamedKey::Enter) => named("Enter"),
        // 空格在 winit 里是 `Named`（不是 `Character`）：必须补上可打印文本，
        // 否则终端 / 文本框收不到空格（`echo hi` 会变成 `echohi`）。
        Key::Named(NamedKey::Space) => (" ".to_owned(), Some(" ".to_owned())),
        Key::Named(NamedKey::Escape) => named(KEY_ESCAPE),
        Key::Named(other) => (format!("{other:?}"), None),
        Key::Character(text) => (text.to_string(), Some(text.to_string())),
        _ => named("Unknown"),
    }
}

struct WindowEntry {
    /// 打开请求票据（与 [`WinitApp::tickets`] 互查）。
    ticket: WindowTicket,
    /// 父槽共享的存活标志：用户点 X 时写 false，父侧下一次 flush 就能重开。
    alive: Option<::std::sync::Arc<::std::sync::atomic::AtomicBool>>,
    /// 建窗参数（`on_frame` 的 `WindowContext.options` 回读）。
    options: WindowOptions,
    runtime: Runtime,
    host: Host,
    pointer: (f64, f64),
    /// 指针是否在本窗口内；`CursorLeft` 后收到的全局按键抬起据此收住捕获。
    cursor_inside: bool,
    ime_caret: Option<Rect>,
    modifiers: ModifiersState,
    last_frame: Instant,
    deadline: Option<Instant>,
    /// 宿主通过 `WindowContext::wake_in` 请求的下一次唤醒。
    app_wake: Option<Instant>,
}

impl WindowEntry {
    fn new(ticket: WindowTicket, options: WindowOptions, runtime: Runtime, host: Host) -> Self {
        let alive = options.alive.clone();
        Self {
            ticket,
            alive,
            options,
            runtime,
            host,
            pointer: (0.0, 0.0),
            cursor_inside: true,
            ime_caret: None,
            modifiers: ModifiersState::empty(),
            last_frame: Instant::now(),
            deadline: None,
            app_wake: None,
        }
    }

    /// 把该窗口下一次定时唤醒刷新到当前时钟。
    fn refresh_deadline(&mut self) {
        let delay = self.runtime.frame_delay().filter(|delay| *delay > 0.0);
        let runtime_deadline = delay.map(|delay| Instant::now() + Duration::from_secs_f64(delay));
        // Widget 定时器与宿主 `wake_in` 取更早者，两者互不覆盖。
        self.deadline = match (runtime_deadline, self.app_wake) {
            (Some(runtime), Some(host)) => Some(runtime.min(host)),
            (runtime, host) => runtime.or(host),
        };
    }
}

/// IME 开关与候选窗位置：只在聚焦且允许 IME 的输入框上打开。
fn sync_ime(entry: &mut WindowEntry) {
    let rect = entry.runtime.focused_ime_rect();
    entry.host.set_ime_allowed(rect.is_some());
    if entry.ime_caret != rect {
        entry.ime_caret = rect;
        if let Some(rect) = rect {
            entry.host.set_ime_cursor_area(rect);
        }
    }
}

/// 关闭一个窗口后是否退出事件循环：仅当没有剩余窗口。
fn should_exit_after_close(remaining: usize) -> bool {
    remaining == 0
}

/// 多窗口应用：每个 `WindowId` 对应一份独立的运行时与宿主。
pub struct WinitApp<H: AppHandler> {
    handler: H,
    pending: Vec<(WindowOptions, WindowTicket)>,
    opener: WindowOpener,
    windows: HashMap<WindowId, WindowEntry>,
    /// 打开票据 → 真实窗口 id；票据先于建窗返回，关闭请求可能早于建窗到达。
    tickets: HashMap<WindowTicket, WindowId>,
    /// 关窗请求早于建窗时先记下，建好后立刻关掉。
    closed_tickets: HashSet<WindowTicket>,
}

impl<H: AppHandler> WinitApp<H> {
    /// 创建应用（窗口在 `resumed` 里创建）。
    #[must_use]
    pub fn new(handler: H, options: WindowOptions, opener: WindowOpener) -> Self {
        Self {
            handler,
            pending: vec![(options, WindowTicket::next())],
            opener,
            windows: HashMap::new(),
            tickets: HashMap::new(),
            closed_tickets: HashSet::new(),
        }
    }

    /// 在事件循环线程建窗并构建该窗口的界面。
    fn create_window(&mut self, event_loop: &ActiveEventLoop, options: WindowOptions, ticket: WindowTicket) {
        let attributes = WindowAttributes::default()
            .with_title(options.title.clone())
            .with_inner_size(::winit::dpi::LogicalSize::new(options.width, options.height));
        let Ok(window) = event_loop.create_window(attributes) else {
            return;
        };
        let window = Arc::new(window);
        let id = window.id();
        let scale = window.scale_factor();
        let mut host = Host::new(window.clone(), scale);
        let mut runtime = Runtime::scaled(options.width, options.height, scale);
        // 邮箱唤醒：任意线程 send 消息后对该窗口发一次重绘请求，数据当帧到达。
        let proxy = self.opener.proxy.clone();
        runtime.set_mailbox_wake(Arc::new(move || {
            let _ = proxy.send_event(UserEvent::Redraw(id));
        }));
        {
            let opener = &self.opener;
            let handler = &mut self.handler;
            let mut app_wake = None;
            let mut ctx = WindowContext {
                id,
                runtime: &mut runtime,
                opener,
                options: &options,
                window: &window,
                host: &mut host,
                wake: &mut app_wake,
            };
            // 子窗口自带工厂时走它；主窗口 / 未指定工厂的窗口走全局 AppHandler。
            match options.builder.clone() {
                Some(builder) => ctx.run_builder(&builder),
                None => handler.build_ui(&mut ctx),
            }
            handler.window_opened(&mut ctx);
            // 建窗后的初始尺寸也走同一条回调：宿主不必为首帧另写一份逻辑。
            let viewport = ctx.runtime.viewport();
            handler.on_resize(&mut ctx, viewport);
            // 宿主在 build_ui / on_resize 中登记的一次性 wake 必须入库；
            // WindowEntry::new 硬编码 None，这里补回填。
            let mut entry = WindowEntry::new(ticket, options, runtime, host);
            entry.app_wake = app_wake;
            entry.refresh_deadline();
            window.request_redraw();
            self.windows.insert(id, entry);
            self.tickets.insert(ticket, id);
            // 极端时序：关闭请求先于 Resumed 到达。
            if self.closed_tickets.remove(&ticket) {
                self.remove_window(event_loop, id);
            }
        }
    }

    /// 统一关窗路径：`CloseRequested` 与两种 opener 关闭都走这里。
    fn remove_window(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        if let Some(entry) = self.windows.remove(&id) {
            self.tickets.remove(&entry.ticket);
            if let Some(alive) = &entry.alive {
                alive.store(false, ::std::sync::atomic::Ordering::Relaxed);
            }
        }
        if should_exit_after_close(self.windows.len()) {
            event_loop.exit();
        }
    }
}

impl<H: AppHandler> ApplicationHandler<UserEvent> for WinitApp<H> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        for (options, ticket) in std::mem::take(&mut self.pending) {
            self.create_window(event_loop, options, ticket);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Open { options, ticket } => self.create_window(event_loop, options, ticket),
            UserEvent::Close(id) => self.remove_window(event_loop, id),
            UserEvent::CloseTicket(ticket) => {
                if let Some(id) = self.tickets.get(&ticket).copied() {
                    self.remove_window(event_loop, id);
                } else {
                    self.closed_tickets.insert(ticket);
                }
            }
            UserEvent::Redraw(id) => {
                if let Some(entry) = self.windows.get(&id) {
                    entry.host.request_redraw();
                }
            }
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: ::winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        // 窗口外释放不会产生 `WindowEvent::MouseInput`：用全局设备事件收住捕获，
        // 否则拖出窗口再松手后，回到窗口仍被旧目标捕获。窗口内的释放由窗口事件处理，
        // 这里靠 `cursor_inside` 避开重复收尾。
        if !matches!(
            event,
            DeviceEvent::Button {
                state: ElementState::Released,
                ..
            }
        ) {
            return;
        }
        let mut redraw = Vec::new();
        for (id, entry) in &mut self.windows {
            if !entry.cursor_inside {
                entry.runtime.pointer_release_outside();
                redraw.push(*id);
            }
        }
        for id in redraw {
            if let Some(entry) = self.windows.get(&id) {
                entry.host.request_redraw();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.remove_window(event_loop, window_id);
            return;
        }
        let Some(entry) = self.windows.get_mut(&window_id) else {
            return;
        };
        let scale = entry.host.scale();
        let mut wants_redraw = false;
        let mut resized = false;

        match event {
            WindowEvent::Resized(size) => {
                entry.runtime.resize(size.width, size.height);
                resized = true;
                wants_redraw = true;
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                // 必须先更新缩放再 resize：Runtime::resize 用当前 scale 反推逻辑视口。
                entry.host.set_scale(scale_factor);
                entry.runtime.set_scale(scale_factor);
                let size = entry.host.window.inner_size();
                entry.runtime.resize(size.width, size.height);
                resized = true;
                wants_redraw = true;
            }
            WindowEvent::CursorEntered { .. } => entry.cursor_inside = true,
            WindowEvent::CursorLeft { .. } => {
                entry.cursor_inside = false;
                entry.runtime.pointer_leave();
                wants_redraw = true;
            }
            WindowEvent::ModifiersChanged(modifiers) => entry.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x / scale;
                let y = position.y / scale;
                entry.pointer = (x, y);
                entry.runtime.pointer_move(x, y);
                wants_redraw = true;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = entry.pointer;
                match button {
                    MouseButton::Left => {
                        if state == ElementState::Pressed {
                            entry.runtime.pointer_down(x, y);
                        } else {
                            entry.runtime.pointer_up(x, y);
                        }
                    }
                    MouseButton::Right => {
                        if state == ElementState::Pressed {
                            entry.runtime.secondary_down(x, y);
                        } else {
                            entry.runtime.secondary_up(x, y);
                        }
                    }
                    MouseButton::Middle | MouseButton::Back | MouseButton::Forward => {
                        let button = match button {
                            MouseButton::Middle => AuxButton::Middle,
                            MouseButton::Back => AuxButton::Back,
                            MouseButton::Forward => AuxButton::Forward,
                            _ => unreachable!(),
                        };
                        if state == ElementState::Pressed {
                            entry.runtime.aux_down(x, y, button);
                        } else {
                            entry.runtime.aux_up(x, y, button);
                        }
                    }
                    _ => {}
                }
                wants_redraw = true;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (delta_x, delta_y) = scroll_delta(delta, scale);
                entry.runtime.wheel(delta_x, delta_y);
                wants_redraw = true;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let (name, text) = translate_key(&event.logical_key);
                let control = entry.modifiers.control_key();
                let shift = entry.modifiers.shift_key();
                let alt = entry.modifiers.alt_key();
                entry.runtime.key_with_alt(&name, text.as_deref(), control, shift, alt);
                wants_redraw = true;
            }
            WindowEvent::Ime(ime) => {
                match ime {
                    Ime::Preedit(text, cursor) => entry.runtime.ime_preedit(&text, cursor),
                    Ime::Commit(text) => entry.runtime.ime_commit(&text),
                    Ime::Enabled | Ime::Disabled => entry.runtime.ime_cancel(),
                }
                wants_redraw = true;
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(entry.last_frame).as_secs_f64();
                entry.last_frame = now;
                // 宿主 wake 只在到期时消费：同窗口一次早期 RedrawRequested
                // （来自鼠标移动、邮箱消息等非 wake 原因）不应把尚未来到的
                // 宿主 wake 抹掉。逐帧重新 arm 的合规宿主不受影响（on_frame
                // 会用新的 deadline 覆盖），但一次性 arm 的宿主现在能可靠等到。
                if entry.app_wake.is_some_and(|deadline| now >= deadline) {
                    entry.app_wake = None;
                }
                {
                    let opener = &self.opener;
                    let handler = &mut self.handler;
                    let window = Arc::clone(&entry.host.window);
                    let mut ctx = WindowContext {
                        id: window_id,
                        runtime: &mut entry.runtime,
                        opener,
                        options: &entry.options,
                        window: &window,
                        host: &mut entry.host,
                        wake: &mut entry.app_wake,
                    };
                    handler.on_frame(&mut ctx);
                }
                let _ = entry.runtime.run_frame(&mut entry.host, dt);
                sync_ime(entry);
                let continuous = entry.runtime.frame_delay() == Some(0.0);
                entry.refresh_deadline();
                if continuous {
                    entry.host.request_redraw();
                }
                return;
            }
            _ => {}
        }

        if resized {
            let window = Arc::clone(&entry.host.window);
            let viewport = entry.runtime.viewport();
            let mut ctx = WindowContext {
                id: window_id,
                runtime: &mut entry.runtime,
                opener: &self.opener,
                options: &entry.options,
                window: &window,
                host: &mut entry.host,
                wake: &mut entry.app_wake,
            };
            self.handler.on_resize(&mut ctx, viewport);
        }

        entry.refresh_deadline();
        if wants_redraw {
            entry.host.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let due: Vec<WindowId> = self
            .windows
            .iter()
            .filter_map(|(id, entry)| entry.deadline.is_some_and(|deadline| now >= deadline).then_some(*id))
            .collect();
        if !due.is_empty() {
            for id in due {
                if let Some(entry) = self.windows.get_mut(&id) {
                    entry.deadline = None;
                    entry.app_wake = None;
                    entry.host.request_redraw();
                }
            }
            return;
        }

        match self.windows.values().filter_map(|entry| entry.deadline).min() {
            Some(deadline) => event_loop.set_control_flow(ControlFlow::WaitUntil(deadline)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// 强制走 X11；只在 Linux 且有 `DISPLAY` 时调用。
#[cfg(target_os = "linux")]
fn build_x11_event_loop() -> Result<EventLoop<UserEvent>, ::winit::error::EventLoopError> {
    use ::winit::platform::x11::EventLoopBuilderExtX11;
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    builder.with_x11();
    builder.build()
}

/// 建事件循环。
///
/// winit 0.30 只看环境变量选一次后端：只要 `WAYLAND_DISPLAY` 非空就走 Wayland，
/// 即使 socket 是坏的也不回退。WSLg 正是这种环境（与 Chromium 一样走 X11 才稳），
/// 所以在 WSL 下显式强制 X11；其它 Linux 保留 winit 的后端优先级，建失败再回退 X11。
fn build_event_loop() -> Result<EventLoop<UserEvent>, ::winit::error::EventLoopError> {
    #[cfg(target_os = "linux")]
    {
        let wsl = ::std::fs::read_to_string("/proc/version")
            .is_ok_and(|version| version.contains("Microsoft") || version.contains("WSL"));
        if wsl && ::std::env::var_os("DISPLAY").is_some() {
            return build_x11_event_loop();
        }
    }
    let event_loop = EventLoop::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "linux")]
    if event_loop.is_err() && ::std::env::var_os("DISPLAY").is_some() {
        return build_x11_event_loop();
    }
    event_loop
}

/// 启动事件循环并打开主窗口；业务可通过 [`WindowContext::opener`] 打开更多窗口。
pub fn run<H: AppHandler>(handler: H, options: WindowOptions) -> Result<(), ::winit::error::EventLoopError> {
    let event_loop = build_event_loop()?;
    let opener = WindowOpener {
        proxy: event_loop.create_proxy(),
    };
    let mut app = WinitApp::new(handler, options, opener);
    event_loop.run_app(&mut app)?;
    Ok(())
}

/// 把平台无关的 [`WindowApp`] 接进 winit 的 `AppHandler`。
///
/// `WindowApp::build_ui(self, ...)` 消费自身，所以 VM 不需要 `Clone`。
struct AppAdapter<A: WindowApp> {
    app: Option<A>,
}

impl<A: WindowApp> AppHandler for AppAdapter<A> {
    fn build_ui(&mut self, ctx: &mut WindowContext<'_>) {
        if let Some(app) = self.app.take() {
            ctx.runtime.mount(app.build_ui(Arc::new(ctx.opener.clone())));
        }
    }
}

/// 启动一个由 `#[view_model(..., ui)]` 生成的窗口应用。
pub fn run_app<A: WindowApp>(app: A) -> Result<(), ::winit::error::EventLoopError> {
    let options = app.options();
    run(AppAdapter { app: Some(app) }, options)
}

#[cfg(test)]
mod tests {
    use ::winit::keyboard::{Key, NamedKey};

    use super::*;

    #[test]
    fn window_options_defaults_and_builder() {
        let options = WindowOptions::new("main");
        assert_eq!(options.width, 640);
        assert_eq!(options.height, 480);
        assert_eq!(options.size(800, 600).width, 800);
    }

    #[test]
    fn closing_the_last_window_exits_but_closing_one_of_many_does_not() {
        assert!(!should_exit_after_close(2), "还有其它窗口时继续运行");
        assert!(!should_exit_after_close(1), "还剩一个窗口时继续运行");
        assert!(should_exit_after_close(0), "最后一个窗口关闭后退出");
    }

    #[test]
    fn named_keys_translate_to_runtime_names() {
        assert_eq!(translate_key(&Key::Named(NamedKey::Tab)), (KEY_TAB.into(), None));
        assert_eq!(
            translate_key(&Key::Named(NamedKey::Backspace)),
            ("Backspace".into(), None)
        );
        assert_eq!(
            translate_key(&Key::Named(NamedKey::ArrowLeft)),
            ("ArrowLeft".into(), None)
        );
        assert_eq!(
            translate_key(&Key::Named(NamedKey::Space)),
            (" ".into(), Some(" ".into())),
            "空格必须带可打印文本，否则终端 / 输入框丢空格"
        );
    }

    #[test]
    fn wheel_forward_moves_the_content_down() {
        // winit 正值 = 内容向下 / 向右移动；运行时的偏移增量正好相反。
        assert_eq!(scroll_delta(MouseScrollDelta::LineDelta(0.0, 1.0), 2.0), (0.0, -24.0));
        assert_eq!(scroll_delta(MouseScrollDelta::LineDelta(0.0, -1.0), 2.0), (0.0, 24.0));
        assert_eq!(
            scroll_delta(MouseScrollDelta::LineDelta(1.0, 0.0), 2.0),
            (-24.0, 0.0),
            "行增量是逻辑像素，不能随 DPI 缩放变短"
        );
        assert_eq!(
            scroll_delta(
                MouseScrollDelta::PixelDelta(::winit::dpi::PhysicalPosition::new(0.0, 12.0)),
                2.0
            ),
            (0.0, -6.0)
        );
    }

    #[test]
    fn write_pixels_packs_rgba8_as_rrggbb() {
        // 不对称通道顺序，R/B 互换时一定挂：品牌蓝 #0052d9 与一组自定义色。
        let src = [
            0x00, 0x52, 0xd9, 255, // #0052d9 → 0x0052d9
            0x12, 0x34, 0x56, 255, // → 0x123456
        ];
        let mut dst = [0; 2];
        write_pixels(&mut dst, &src, 2, Rect::new(0.0, 0.0, 2.0, 1.0), false);
        assert_eq!(dst, [0x0052d9, 0x123456]);

        let mut dst = [0xdead_beef; 2];
        write_pixels(&mut dst, &src, 2, Rect::new(1.0, 0.0, 2.0, 1.0), true);
        assert_eq!(dst, [0xdead_beef, 0x123456], "局部写入也走同一通道顺序");
    }

    #[test]
    fn partial_present_only_touches_the_damage_rect() {
        let (width, height) = (4, 3);
        let src: Vec<u8> = (0..(width * height))
            .flat_map(|index| [index as u8, 0, 0, 255])
            .collect();
        let sentinel = 0xdead_beef;
        let mut dst = vec![sentinel; width * height];

        write_pixels(&mut dst, &src, width, Rect::new(1.0, 1.0, 3.0, 2.0), true);
        assert_eq!(dst[0], sentinel, "区域外不能被改写");
        assert_eq!(dst[4], sentinel, "区域外不能被改写");
        assert_eq!(dst[5], 5 << 16, "区域内按像素索引写入");
        assert_eq!(dst[6], 6 << 16, "区域内按像素索引写入");

        write_pixels(&mut dst, &src, width, Rect::new(0.0, 0.0, 4.0, 3.0), false);
        assert_eq!(
            dst,
            (0..12).map(|value| value << 16).collect::<Vec<_>>(),
            "age 不等于 1 时整帧写入"
        );
    }
}
