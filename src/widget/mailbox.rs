//! 跨线程消息邮箱：后台线程把数据交给界面实例的唯一入口。
//!
//! 后台线程不共享 `Ctx`、不碰 `Dom`：它拿到的 [`Mailbox`] 只是一个
//! 「投递 + 唤醒」的线程安全句柄。消息在帧内**事件之后、命令之前**统一派发给
//! 归属实例（`Component::message`），不沿父链冒泡；失效由派发期写入 DOM 的
//! 写入点照常上报，消息本身不携带失效语义。
//!
//! 队列无背压：发送频率由业务自律（终端滚动这类高频源应合并后发送）。

use std::any::Any;
use std::sync::{Arc, Mutex, RwLock};

use crate::dom::WidgetId;

/// 平台注册的唤醒回调：`Mailbox::send` 投递后调用，通常是对该窗口发一次重绘请求。
pub(crate) type MailboxWake = Arc<dyn Fn() + Send + Sync>;

/// 一窗口一份的消息枢纽：队列 + 平台唤醒回调。
///
/// 由 [`super::tree::WidgetTree`] 持有（经 `Channels` 共享）；Runtime / 平台层经
/// [`MailboxHub::set_wake`] 注册唤醒。
#[derive(Default)]
pub(crate) struct MailboxHub {
    queue: Mutex<Vec<(WidgetId, Box<dyn Any + Send>)>>,
    wake: RwLock<Option<MailboxWake>>,
}

impl MailboxHub {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 投递一条消息并触发唤醒。
    pub(crate) fn push(&self, target: WidgetId, message: Box<dyn Any + Send>) {
        self.queue.lock().expect("邮箱队列锁未投毒").push((target, message));
        self.notify();
    }

    fn notify(&self) {
        let wake = self.wake.read().expect("唤醒回调锁未投毒").clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    /// 注册 / 覆盖平台唤醒回调（派发不依赖它：没有平台时消息在下一帧到达）。
    pub(crate) fn set_wake(&self, wake: MailboxWake) {
        *self.wake.write().expect("唤醒回调锁未投毒") = Some(wake);
    }

    /// 取走全部待派发消息（帧首调用一次）。
    pub(crate) fn take(&self) -> Vec<(WidgetId, Box<dyn Any + Send>)> {
        std::mem::take(&mut self.queue.lock().expect("邮箱队列锁未投毒"))
    }
}

/// 一个实例的线程安全邮箱句柄；克隆即共享同一个队列入口。
#[derive(Clone)]
pub struct Mailbox {
    hub: Arc<MailboxHub>,
    target: WidgetId,
}

impl Mailbox {
    pub(crate) fn new(hub: Arc<MailboxHub>, target: WidgetId) -> Self {
        Self { hub, target }
    }

    /// 归属实例；派发落点。
    #[must_use]
    pub fn target(&self) -> WidgetId {
        self.target
    }

    /// 从任意线程投递一条消息；归属实例在下一帧的 `Component::message` 里收到。
    ///
    /// 实例已卸载时消息在派发点被静默丢弃（与命令的句柄失效契约一致）。
    pub fn send(&self, message: impl Any + Send) {
        self.hub.push(self.target, Box::new(message));
    }
}

impl std::fmt::Debug for Mailbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mailbox").field("target", &self.target).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_takes_round_trip_and_wakes() {
        let hub = Arc::new(MailboxHub::new());
        let mailbox = Mailbox::new(Arc::clone(&hub), WidgetId::null());

        let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        hub.set_wake(Arc::new(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }));

        mailbox.send(7_u32);
        mailbox.send("文本".to_string());

        let messages = hub.take();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].0, WidgetId::null());
        assert_eq!(messages[0].1.downcast_ref::<u32>(), Some(&7));
        assert_eq!(messages[1].1.downcast_ref::<String>().map(String::as_str), Some("文本"));
        assert_eq!(
            woken.load(std::sync::atomic::Ordering::Relaxed),
            2,
            "每次 send 都唤醒一次"
        );
        assert!(hub.take().is_empty(), "取走后再取应为空");
    }
}
