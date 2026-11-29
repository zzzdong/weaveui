//! 图片声明值：已解码的 RGBA8 位图，不在 `dom` 内做解码。
//!
//! 与 `render` 分工一致：资源层负责解码，库只把像素交给场景图元。
//! `PartialEq` 按 `Arc` 身份比较，避免每帧样式比较整张图。

use std::sync::Arc;

/// 一张已解码的 RGBA8 位图。
#[derive(Debug, Clone)]
pub struct ImageData {
    /// 像素宽。
    pub width: u32,
    /// 像素高。
    pub height: u32,
    /// 非预乘 RGBA8，长度必须是 `4 * width * height`。
    pub pixels: Arc<[u8]>,
}

impl ImageData {
    /// 校验尺寸与缓冲长度；非法长度返回 `None`。
    #[must_use]
    pub fn new(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Self> {
        let pixels = pixels.into();
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        (pixels.len() == expected).then_some(Self { width, height, pixels })
    }

    /// 像素尺寸（逻辑像素的 intrinsic size）。
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl PartialEq for ImageData {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height && Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_length_is_validated() {
        assert!(ImageData::new(2, 2, vec![0; 16]).is_some());
        assert!(ImageData::new(2, 2, vec![0; 15]).is_none());
        assert!(ImageData::new(u32::MAX, u32::MAX, Vec::new()).is_none());
    }

    #[test]
    fn equality_is_by_identity_not_contents() {
        let a = ImageData::new(1, 1, vec![1, 2, 3, 4]).expect("合法");
        let b = ImageData::new(1, 1, a.pixels.clone()).expect("合法");
        let c = ImageData::new(1, 1, vec![1, 2, 3, 4]).expect("合法");
        assert_eq!(a, b, "同一份 Arc 视为同一张图");
        assert_ne!(a, c, "新缓冲即使内容相同也视为新资源");
    }
}
