//! 平台宿主能力。窗口、离屏与测试各自实现，Runtime 不认识 winit。

use crate::dom::Cursor;
use crate::geom::Rect;
use crate::scene::FrameBuffer;

/// 一帧结束时 Runtime 需要宿主提供的能力。
pub trait PlatformHost {
    /// 把帧缓冲呈现出来；`region` 是本帧重画的物理像素矩形。
    fn present(&mut self, frame: &FrameBuffer, region: Rect);

    /// 更新鼠标指针形状。
    fn set_cursor(&mut self, cursor: Cursor);

    /// 读取系统剪贴板。
    fn clipboard(&self) -> Option<String>;

    /// 写入系统剪贴板。
    fn set_clipboard(&mut self, text: &str);

    /// 是否允许 IME；只有聚焦输入框时才打开。
    fn set_ime_allowed(&mut self, _allowed: bool) {}

    /// 上报组合区光标矩形。
    fn set_ime_cursor_area(&mut self, _rect: Rect) {}
}

/// 离屏 / 单测用的宿主：记录呈现过的区域，不真正上屏。
#[derive(Debug, Default)]
pub struct NoHost {
    /// 每次 `present` 的区域。
    pub presented: Vec<Rect>,
    /// 最后一次指针形状。
    pub cursor: Cursor,
    /// 模拟剪贴板。
    pub clipboard: Option<String>,
}

impl PlatformHost for NoHost {
    fn present(&mut self, _frame: &FrameBuffer, region: Rect) {
        self.presented.push(region);
    }

    fn set_cursor(&mut self, cursor: Cursor) {
        self.cursor = cursor;
    }

    fn clipboard(&self) -> Option<String> {
        self.clipboard.clone()
    }

    fn set_clipboard(&mut self, text: &str) {
        self.clipboard = Some(text.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_host_records_presentation_and_clipboard() {
        let mut host = NoHost::default();
        let frame = FrameBuffer::new(8, 8);
        host.present(&frame, crate::geom::rect(1.0, 2.0, 3.0, 4.0));
        host.set_cursor(Cursor::Text);
        host.set_clipboard("hi");
        assert_eq!(host.presented, vec![crate::geom::rect(1.0, 2.0, 3.0, 4.0)]);
        assert_eq!(host.cursor, Cursor::Text);
        assert_eq!(host.clipboard(), Some("hi".to_owned()));
    }
}
