//! 命令路由：把原语上报的命令投给归属 Widget，并沿逻辑树向上冒泡。
//!
//! `RawCommand::target` 始终是最初落点（origin）；路由游标单独表示当前接收实例。
//! 未消费的命令沿 `WidgetTree` 的逻辑父链上行，直到被消费或到达根。

use crate::dom::{RawCommand, WidgetId};

use super::tree::{CommandOutcome, TimerRequest, WidgetTree};

/// 单次路由的命令上限（自激保护）。
pub const MAX_COMMANDS: usize = 4096;

/// 跨帧积压上限。
pub const MAX_PENDING: usize = 1024;

/// 单条命令沿逻辑树的最大跳数（防御异常深链；不计入命令预算）。
const MAX_COMMAND_HOPS: usize = 64;

/// 一次路由的统计。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RouteReport {
    /// 被消费的命令数。
    pub handled: usize,
    /// 是否触达上限（自激保护）。
    pub exhausted: bool,
    /// 留到下一帧的命令数。
    pub pending: usize,
    /// 因超出预算被丢弃的命令数（诊断用；正常界面恒为 0）。
    pub dropped: usize,
}

#[derive(Debug)]
struct WidgetTimer {
    target: WidgetId,
    deadline: f64,
    tag: u64,
}

/// 命令路由器；跨帧保留未处理完的批次。
#[derive(Debug, Default)]
pub struct CommandRouter {
    pending: Vec<RawCommand>,
    timers: Vec<WidgetTimer>,
    /// 尚未落到时间轴上的定时请求；下一次 tick 时定到期。
    pending_wakes: Vec<(WidgetId, f64, u64)>,
    /// 自上次路由报告以来各丢弃路径累计的数量。
    dropped: usize,
}

impl CommandRouter {
    /// 空路由器。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 处理一批命令；`now` 是运行时时钟（秒），用于给 Widget 定时器定到期时刻。
    pub fn run(
        &mut self,
        app: &mut WidgetTree,
        dom: &mut crate::dom::Dom,
        commands: Vec<RawCommand>,
        now: f64,
    ) -> RouteReport {
        // 卸载可能发生在派发内部（Ctx::unmount），没有独立通道通知路由器；
        // 每次路由入口按实例表现存性清扫死定时器，避免长延时项滞留。
        self.prune_dead(app);
        let mut report = RouteReport {
            dropped: std::mem::take(&mut self.dropped),
            ..RouteReport::default()
        };
        let mut budget = MAX_COMMANDS;
        self.pending.extend(commands);

        while !self.pending.is_empty() {
            if budget == 0 {
                report.exhausted = true;
                report.dropped += self.pending.len();
                self.pending.clear();
                break;
            }
            let batch = std::mem::take(&mut self.pending);
            for command in batch {
                let origin = command.target();
                let mut recipient = origin;
                let mut hops = 0;
                loop {
                    if budget == 0 {
                        report.exhausted = true;
                        break;
                    }
                    budget = budget.saturating_sub(1);
                    let Some(outcome) = app.handle_command(recipient, &command, dom) else {
                        // 落点已卸载：命令静默丢弃（句柄失效契约）。
                        break;
                    };
                    if outcome.consumed {
                        report.handled += 1;
                    }
                    self.enqueue(outcome.commands);
                    self.register_timers(outcome.timers, now);
                    if outcome.consumed || hops >= MAX_COMMAND_HOPS {
                        break;
                    }
                    let Some(parent) = app.parent_of(recipient) else {
                        break;
                    };
                    recipient = parent;
                    hops += 1;
                }
            }
        }
        report.pending = self.pending.len();
        report
    }

    /// 应用帧 tick 的产物：命令进队列，定时器立刻进时间轴。
    pub(crate) fn apply_tick_outcomes(
        &mut self,
        app: &mut WidgetTree,
        outcomes: Vec<(WidgetId, CommandOutcome)>,
        now: f64,
    ) -> usize {
        self.prune_dead(app);
        let mut requests = 0;
        for (id, outcome) in outcomes {
            if !app.contains(id) {
                continue;
            }
            self.enqueue(outcome.commands);
            self.register_timers(outcome.timers, now);
        }
        requests += usize::from(!self.pending.is_empty());
        requests
    }

    /// 取出已到期的定时器命令。
    pub fn take_due(&mut self, now: f64) -> Vec<RawCommand> {
        // 先把非派发期登记的请求落到时间轴：注册时没有时钟，到期时刻在第一次 tick 时确定。
        for (target, delay, tag) in std::mem::take(&mut self.pending_wakes) {
            self.register_timers(vec![TimerRequest { target, delay, tag }], now);
        }
        let mut due = Vec::new();
        self.timers.retain(|timer| {
            if timer.deadline <= now {
                due.push(RawCommand::Timer {
                    target: timer.target,
                    tag: timer.tag,
                });
                false
            } else {
                true
            }
        });
        due
    }

    /// 为某个实例登记定时请求（非派发期用；到期时刻在下次 tick 时定）。
    pub(crate) fn wake_in(&mut self, target: WidgetId, delay: f64, tag: u64) {
        self.pending_wakes.push((target, delay.max(0.0), tag));
    }

    /// 最近一次定时器到期时刻；没有定时器时为 `None`。
    #[must_use]
    pub fn next_deadline(&self) -> Option<f64> {
        if !self.pending_wakes.is_empty() {
            // 还没落到时间轴上：下一帧立刻 tick 一次，把它精确化。
            return Some(0.0);
        }
        self.timers
            .iter()
            .map(|timer| timer.deadline)
            .fold(None, |a, b| Some(a.map_or(b, |a: f64| a.min(b))))
    }

    pub(crate) fn enqueue(&mut self, commands: Vec<RawCommand>) {
        if commands.is_empty() {
            return;
        }
        if self.pending.len() + commands.len() > MAX_PENDING {
            let room = MAX_PENDING.saturating_sub(self.pending.len());
            self.dropped += commands.len() - room;
            self.pending.extend(commands.into_iter().take(room));
            return;
        }
        self.pending.extend(commands);
    }

    /// 按实例表现存性清扫定时器：卸载后的长延时请求不该留到自然到期。
    fn prune_dead(&mut self, app: &WidgetTree) {
        self.timers.retain(|timer| app.contains(timer.target));
        self.pending_wakes.retain(|(target, _, _)| app.contains(*target));
    }

    fn register_timers(&mut self, timers: Vec<TimerRequest>, now: f64) {
        for timer in timers {
            let deadline = now + timer.delay.max(0.0);
            if let Some(existing) = self
                .timers
                .iter_mut()
                .find(|entry| entry.target == timer.target && entry.tag == timer.tag)
            {
                existing.deadline = deadline;
            } else {
                self.timers.push(WidgetTimer {
                    target: timer.target,
                    deadline,
                    tag: timer.tag,
                });
            }
        }
    }
}
