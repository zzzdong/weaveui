//! 拖放状态机（纯值，不碰事件队列与宿主）。
//!
//! Runtime 负责命中与指针捕获；这里只决定“何时算拖动”以及产出哪些业务命令。

use crate::dom::{DragPayload, Element, RawCommand, WidgetId};
use crate::geom::Point;

/// 超过该距离（逻辑像素平方）才算拖动，避免与点击竞争。
const THRESHOLD_SQ: f64 = 4.0 * 4.0;

/// 一次主键按下后可能演变成的拖放状态。
#[derive(Debug, Clone)]
pub(super) struct DragState {
    source: Element,
    widget: WidgetId,
    key: Element,
    payload: DragPayload,
    start: Point,
    active: bool,
}

impl DragState {
    pub(super) fn new(source: Element, widget: WidgetId, key: Element, payload: DragPayload, start: Point) -> Self {
        Self {
            source,
            widget,
            key,
            payload,
            start,
            active: false,
        }
    }

    pub(super) fn source(&self) -> Element {
        self.source
    }

    pub(super) fn payload(&self) -> &DragPayload {
        &self.payload
    }

    pub(super) fn is_active(&self) -> bool {
        self.active
    }

    /// 根据当前指针位置推进状态，返回需要发给源 Widget 的命令。
    pub(super) fn move_to(&mut self, point: Point) -> Vec<RawCommand> {
        let dx = point.x - self.start.x;
        let dy = point.y - self.start.y;
        let mut out = Vec::with_capacity(2);
        if !self.active && dx * dx + dy * dy >= THRESHOLD_SQ {
            self.active = true;
            out.push(RawCommand::DragStart {
                target: self.widget,
                key: self.key,
                payload: self.payload.clone(),
                start_x: self.start.x,
                start_y: self.start.y,
                x: point.x,
                y: point.y,
            });
        }
        if self.active {
            out.push(RawCommand::DragMove {
                target: self.widget,
                key: self.key,
                x: point.x,
                y: point.y,
            });
        }
        out
    }

    /// 构造投放命令（目标 Widget 已确认接受负载）。
    pub(super) fn drop_command(&self, target: WidgetId, key: Element, point: Point) -> RawCommand {
        RawCommand::Drop {
            target,
            key,
            source: self.widget,
            source_key: self.key,
            payload: self.payload.clone(),
            x: point.x,
            y: point.y,
        }
    }

    /// 构造结束命令并消耗状态。
    pub(super) fn end(self, dropped: bool, point: Point) -> RawCommand {
        RawCommand::DragEnd {
            target: self.widget,
            key: self.key,
            dropped,
            x: point.x,
            y: point.y,
        }
    }
}
