//! Self-contained RGBA8 bitmap (pixmap).
//!
//! Images in render enter the IR as **already-decoded RGBA8 bitmaps**; the rendering
//! library **does not decode** — consistent with the text layer's principle of "the caller
//! lays out, the renderer consumes a self-contained [`crate::text::TextLayout`]". Decoding (PNG
//! parsing or
//! other formats) is the caller's / resource-loading layer's responsibility; render only
//! holds and draws ready pixels.
//!
//! This type is **decoupled** from any specific rendering backend (vello / SVG / …), owning its
//! own `Arc<[u8]>` plus width/height, and each backend consumes it as needed:
//! - Raster backends (vello) take the RGBA8 pixels directly for scaling / blit;
//! - SVG encodes them to PNG via [`Pixmap::to_png`] and embeds the result.
//!
//! ## PNG codec
//! - [`Pixmap::to_png`]: RGBA8 → PNG bytes (for SVG embedding or raster export paths).
//! - [`Pixmap::decode_png`]: PNG bytes → RGBA8 (convenience entry, available by default).
//! - Decoding other formats (jpeg / webp / gif …) requires the `extra-image-codecs`
//!   feature (depends on `image`).
//!
//! ## Coordinate / memory conventions
//! - RGBA8 is tightly packed: `stride = 4 * width`, row-major, starting from the top-left.
//! - No color-space / gamma handling; transparency is plain (non-premultiplied) alpha.

use std::sync::Arc;

use crate::geom::{Color, Rect};

/// RGBA8 bitmap.
///
/// 同时充当**持久帧缓冲**：像素是 `Arc<[u8]>`，因此区域补丁可以零拷贝共享；
/// 需要写入时 `Arc::make_mut` 只在独占时原地修改，否则才复制。
/// 上屏 / 区域回写都走这一份类型，不再有第二套 `FrameBuffer`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixmap {
    width: u32,
    height: u32,
    /// RGBA8 pixels; length is always `4 * width * height`.
    pixels: Arc<[u8]>,
}

impl Pixmap {
    /// 全透明位图。
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: Arc::from(vec![0u8; width as usize * height as usize * 4]),
        }
    }

    /// 用某个颜色铺满。
    #[must_use]
    pub fn filled(width: u32, height: u32, color: Color) -> Self {
        let mut pixmap = Self::new(width, height);
        pixmap.clear(color);
        pixmap
    }

    /// Construct from already-decoded RGBA8 pixels. The length must be
    /// `4 * width * height`, otherwise `None` is returned.
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Self> {
        let pixels = pixels.into();
        let expect = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if pixels.len() != expect {
            return None;
        }
        Some(Self { width, height, pixels })
    }

    /// Pixel width.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Pixel height.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// RGBA8 pixel slice (`len = 4 * width * height`).
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// 取走像素缓冲（零拷贝）：内部本来就是 `Arc<[u8]>`。
    ///
    /// 需要把一帧渲染结果继续交给别的消费者（例如作为声明层的 `ImageData`）时用它，
    /// 不要 `pixels().to_vec()` 再复制整帧。
    #[must_use]
    pub fn into_pixels(self) -> Arc<[u8]> {
        self.pixels
    }

    /// 可变像素（独占时原地修改，共享时才复制）。
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        Arc::make_mut(&mut self.pixels)
    }

    /// 用颜色铺满。
    pub fn clear(&mut self, color: Color) {
        let rgba = color.to_array();
        for chunk in self.pixels_mut().as_chunks_mut::<4>().0 {
            *chunk = rgba;
        }
    }

    /// 读一个像素。
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        Some([
            self.pixels[at],
            self.pixels[at + 1],
            self.pixels[at + 2],
            self.pixels[at + 3],
        ])
    }

    /// 把一块区域补丁**覆盖拷回**（区域位图已包含合成结果，不能再 alpha 混合）。
    ///
    /// # Panics
    ///
    /// `region` 超出缓冲边界，或补丁尺寸与 `region` 不一致时 panic——这两种都是调用方的
    /// 坐标错误，静默裁剪会掩盖 bug。
    pub fn blit(&mut self, region: Rect, patch: &Pixmap) {
        let x = region.min_x() as i32;
        let y = region.min_y() as i32;
        let w = patch.width as usize;
        let h = patch.height as usize;

        assert!(
            x >= 0 && y >= 0 && x as u32 + w as u32 <= self.width && y as u32 + h as u32 <= self.height,
            "区域 {region:?} 超出帧缓冲 {}x{}",
            self.width,
            self.height
        );
        assert_eq!(
            (w, h),
            (region.width() as usize, region.height() as usize),
            "位图尺寸必须与区域一致"
        );

        let row_bytes = w * 4;
        let src = patch.pixels();
        let dst = Arc::make_mut(&mut self.pixels);
        for row in 0..h {
            let dst_at = ((y as usize + row) * self.width as usize + x as usize) * 4;
            let src_at = row * row_bytes;
            dst[dst_at..dst_at + row_bytes].copy_from_slice(&src[src_at..src_at + row_bytes]);
        }
    }

    /// Encode to PNG bytes (`png` is a permanent dependency: RGBA8 → PNG).
    #[must_use]
    pub fn to_png(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() + 64);
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("[render] PNG encoding: write header failed");
            writer
                .write_image_data(&self.pixels)
                .expect("[render] PNG encoding: write image data failed");
        }
        out
    }

    /// Decode PNG bytes into RGBA8. Returns `None` for non-PNG input or decode failure.
    #[must_use]
    pub fn decode_png(bytes: &[u8]) -> Option<Self> {
        // `png` 默认 Transformations::IDENTITY：palette/indexed 图每像素只给一个调色板
        // 索引、低深度灰度仍是 packed bits，`normalize_to_rgba8` 无法还原成真彩色。
        // 显式 EXPAND + STRIP_16 让解码器完成调色板展开、tRNS→alpha、<8bit→8bit、
        // 16bit→8bit，输出恒为 Grayscale(A)/Rgb(A)。
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0u8; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        // Normalize to RGBA8: expand to RGBA / strip 16-bit.
        let (color, depth) = reader.output_color_type();
        let (w, h) = (info.width, info.height);
        let rgba = normalize_to_rgba8(buf, color, depth, w, h)?;
        Self::from_rgba8(w, h, rgba)
    }
}

/// Normalize a decoded raw buffer to RGBA8 (handles grayscale / palette / 16-bit /
/// missing-alpha combinations).
fn normalize_to_rgba8(
    buf: Vec<u8>,
    color: png::ColorType,
    depth: png::BitDepth,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let n = (width as usize) * (height as usize);
    let bpp = match color {
        png::ColorType::Grayscale => 1usize,
        png::ColorType::Rgb => 3,
        png::ColorType::Indexed => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgba => 4,
    };
    // Bytes per pixel after normalization (should always be 8-bit).
    let chan = if depth == png::BitDepth::Eight { 1 } else { 2 };
    if buf.len() < n * bpp * chan {
        return None;
    }
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let base = i * bpp * chan;
        // 8-bit: take that channel byte; 16-bit: take the high byte (MSB first).
        let byte = |idx: usize| buf[base + idx * chan];
        let (r, g, b, a) = match color {
            png::ColorType::Grayscale => {
                let v = byte(0);
                (v, v, v, 255)
            }
            png::ColorType::GrayscaleAlpha => {
                let v = byte(0);
                (v, v, v, byte(1))
            }
            png::ColorType::Rgb => (byte(0), byte(1), byte(2), 255),
            png::ColorType::Rgba => (byte(0), byte(1), byte(2), byte(3)),
            // decode_png 设置了 EXPAND | STRIP_16，palette 会在解码层展开为 Rgb/Rgba，
            // 此处不可达；保守回退为灰度以免把残留索引当真彩色。
            png::ColorType::Indexed => {
                let v = byte(0);
                (v, v, v, 255)
            }
        };
        out.extend_from_slice(&[r, g, b, a]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_buffer_is_transparent() {
        let pixmap = Pixmap::new(2, 2);
        assert_eq!(pixmap.pixels().len(), 16);
        assert_eq!(pixmap.pixel(0, 0), Some([0, 0, 0, 0]));
        assert_eq!(pixmap.pixel(2, 0), None, "越界返回 None");
    }

    #[test]
    fn clear_fills_every_pixel() {
        let mut pixmap = Pixmap::new(2, 2);
        pixmap.clear(Color::rgb(1, 2, 3));
        assert_eq!(pixmap.pixel(1, 1), Some([1, 2, 3, 0xff]));
    }

    #[test]
    fn from_rgba8_validates_length() {
        assert!(Pixmap::from_rgba8(2, 2, vec![0u8; 16]).is_some());
        assert!(Pixmap::from_rgba8(2, 2, vec![0u8; 15]).is_none());
        assert!(Pixmap::from_rgba8(0, 0, vec![] as Vec<u8>).is_some());
    }

    #[test]
    fn png_roundtrip() {
        let pixels: Vec<u8> = (0..4u32 * 3 * 3).map(|i| (i % 251) as u8).collect();
        let pm = Pixmap::from_rgba8(3, 3, pixels).unwrap();
        let png = pm.to_png();
        let back = Pixmap::decode_png(&png).unwrap();
        assert_eq!(back.width(), 3);
        assert_eq!(back.height(), 3);
        assert_eq!(back.pixels(), pm.pixels());
    }

    #[test]
    fn decode_png_rejects_garbage() {
        assert!(Pixmap::decode_png(b"not a png").is_none());
    }

    /// 缺陷回归：palette/indexed PNG 必须展开为真彩色，而非把索引当灰度。
    ///
    /// 修复前 `png` 解码器默认 Transformations::IDENTITY，2×2 调色板图解码后
    /// 每个字节是调色板索引，normalize 将其当作灰度值（红→灰），颜色完全错乱；
    /// tRNS（调色板透明度）也一并丢失。修复后在解码层 EXPAND + STRIP_16。
    #[test]
    fn decode_png_expands_palette_and_trns() {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 2);
            enc.set_color(png::ColorType::Indexed);
            enc.set_depth(png::BitDepth::Eight);
            // PLTE：entry0 = 红，entry1 = 绿。
            enc.set_palette(vec![0xff, 0x00, 0x00, 0x00, 0xff, 0x00]);
            // tRNS：entry0 不透明，entry1 半透明（128）。
            enc.set_trns(vec![0xff, 0x80]);
            let mut writer = enc.write_header().expect("编码头失败");
            // 每像素一个索引：0,1,1,0。
            writer.write_image_data(&[0u8, 1, 1, 0]).expect("写入像素失败");
        }
        let pm = Pixmap::decode_png(&out).expect("palette PNG 应能解码");
        let px = pm.pixels();
        assert_eq!(&px[0..4], &[0xff, 0x00, 0x00, 0xff], "索引0 应为不透明红");
        assert_eq!(&px[4..8], &[0x00, 0xff, 0x00, 0x80], "索引1 应为半透明绿");
        assert_eq!(&px[8..12], &[0x00, 0xff, 0x00, 0x80]);
        assert_eq!(&px[12..16], &[0xff, 0x00, 0x00, 0xff]);
    }
}
