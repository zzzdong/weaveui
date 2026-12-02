//! 内置控件图标的矢量几何。
//!
//! 路径固定在 0..1 的归一化坐标里，绘制时再映射到实际盒子；因此图标不依赖字体、
//! 系统区域设置或任何二进制资产，跨平台外观一致。元素层只依赖 `geom`（kurbo）。
//!
//! ## 第三方图标许可
//!
//! 全部内置图标的路径取自 TDesign Icons
//! （https://github.com/Tencent/tdesign-icons），按 MIT License 引入：
//!
//! MIT License
//!
//! Copyright (c) 2021-present TDesign
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this
//! software and associated documentation files (the "Software"), to deal in the Software
//! without restriction, including without limitation the rights to use, copy, modify,
//! merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
//! permit persons to whom the Software is furnished to do so, subject to the following
//! conditions:
//!
//! The above copyright notice and this permission notice shall be included in all copies
//! or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
//! INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
//! PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT
//! HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF
//! CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE
//! OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::geom::{Affine, BezPath};

#[path = "tdesign_icons.rs"]
mod tdesign_icons;

/// 图标的描边路径与归一化线宽。
#[derive(Debug, Clone, PartialEq)]
pub struct IconGeometry {
    /// 归一化坐标下的路径（0..1），**共享只读**：重复取同一图标只做 `Arc` 克隆。
    ///
    /// 填充型图标在解析期已经 `close_path`，绘制时直接用 `closed = false` 填充，
    /// 避免后端为了闭合再复制一次路径。
    pub path: Arc<BezPath>,
    /// 归一化线宽，相对图标边长；填充型图标为 0。
    pub stroke_width: f64,
    /// 是否按填充而非描边绘制（TDesign 的 `*-filled` 图标）。
    pub filled: bool,
}

/// 内置图标种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// 勾选标记。
    Check,
    /// 下拉箭头。
    ChevronDown,
    /// 成功（圆内勾）。
    CheckCircle,
    /// 信息（圆内 i）。
    InfoCircle,
    /// 警告（三角叹号，TDesign error-triangle）。
    WarningCircle,
    /// 错误（圆内叉）。
    ErrorCircle,
    /// 关闭。
    Close,
    /// 星形（评分）。
    Star,
    /// 左箭头。
    ChevronLeft,
    /// 右箭头。
    ChevronRight,
    /// 加号。
    Plus,
    /// 减号。
    Minus,
    /// 加载中的弧线。
    Spinner,
    /// 电源 / 断开（TDesign poweroff）。
    Poweroff,
    /// 清屏 / 擦除（TDesign clear）。
    Clear,
    /// 侧栏 / 菜单（TDesign menu）。
    Menu,
    /// 文件夹 / SFTP（TDesign folder）。
    Folder,
    /// 发送（TDesign send）。
    Send,
    /// 终端（TDesign terminal）。
    Terminal,
    /// 按名字取 TDesign 图标表中的任意图标（见 `Icon::named`）。
    Named(&'static str),
}

impl Icon {
    /// 按 TDesign SVG 文件名（不含 `.svg`）取图标。
    ///
    /// 名字不存在时绘制退化为 `Plus`，不会 panic。
    #[must_use]
    pub const fn named(name: &'static str) -> Self {
        Self::Named(name)
    }

    /// 按运行时字符串查表取图标；名字必须在 TDesign 表中。
    #[must_use]
    pub fn from_tdesign_name(name: &str) -> Option<Self> {
        tdesign_icons::lookup(name).map(|entry| Self::Named(entry.name))
    }

    /// 当前 TDesign 图标表中的名字数量。
    #[must_use]
    pub fn tdesign_count() -> usize {
        tdesign_icons::ICONS.len()
    }

    /// 全部图标（测试遍历与内省用）。
    pub const ALL: [Self; 19] = [
        Self::Check,
        Self::ChevronDown,
        Self::CheckCircle,
        Self::InfoCircle,
        Self::WarningCircle,
        Self::ErrorCircle,
        Self::Close,
        Self::Star,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::Plus,
        Self::Minus,
        Self::Spinner,
        Self::Poweroff,
        Self::Clear,
        Self::Menu,
        Self::Folder,
        Self::Send,
        Self::Terminal,
    ];

    /// 默认边长（逻辑像素），与 TDesign `--td-size-6` 对齐。
    #[must_use]
    pub const fn default_size(self) -> f64 {
        16.0
    }

    /// 内置变体对应的 TDesign SVG 名。
    #[must_use]
    pub const fn tdesign_name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::ChevronDown => "chevron-down",
            Self::CheckCircle => "check-circle",
            Self::InfoCircle => "info-circle",
            Self::WarningCircle => "error-triangle",
            Self::ErrorCircle => "error-circle",
            Self::Close => "close",
            Self::Star => "star",
            Self::ChevronLeft => "chevron-left",
            Self::ChevronRight => "chevron-right",
            Self::Plus => "add",
            Self::Minus => "minus",
            Self::Spinner => "loading",
            Self::Poweroff => "poweroff",
            Self::Clear => "clear",
            Self::Menu => "menu",
            Self::Folder => "folder",
            Self::Send => "send",
            Self::Terminal => "terminal",
            Self::Named(name) => name,
        }
    }

    /// 取归一化路径几何；所有内置变体都走 TDesign 表。
    #[must_use]
    pub fn geometry(self) -> IconGeometry {
        tdesign_geometry(self.tdesign_name()).unwrap_or_else(|| tdesign_geometry("add").expect("TDesign add 必须存在"))
    }
}

/// 按名字解析 TDesign 图标；解析结果按线程缓存，避免每帧重复解析 SVG path。
fn tdesign_geometry(name: &str) -> Option<IconGeometry> {
    thread_local! {
        static CACHE: RefCell<HashMap<&'static str, IconGeometry>> = RefCell::new(HashMap::new());
    }
    let entry = tdesign_icons::lookup(name)?;
    if let Some(cached) = CACHE.with(|cache| cache.borrow().get(entry.name).cloned()) {
        return Some(cached);
    }
    let mut path = BezPath::from_svg(tdesign_icons::path(entry)).ok()?;
    path.apply_affine(Affine::scale(1.0 / 24.0));
    // 填充型在解析期闭合一次：绘制用 `closed = false`，后端不再为闭合克隆路径。
    if entry.filled {
        path.close_path();
    }
    let geometry = IconGeometry {
        path: Arc::new(path),
        stroke_width: if entry.filled { 0.0 } else { 2.0 / 24.0 },
        filled: entry.filled,
    };
    CACHE.with(|cache| {
        cache.borrow_mut().insert(entry.name, geometry.clone());
    });
    Some(geometry)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::geom::PathEl;

    use super::*;

    #[test]
    fn cached_geometry_shares_one_path_per_icon() {
        let first = Icon::Close.geometry();
        let second = Icon::Close.geometry();
        assert!(
            Arc::ptr_eq(&first.path, &second.path),
            "同一图标的重复取用必须共享同一份路径，不能每次克隆 BezPath"
        );
        assert!(!Arc::ptr_eq(&first.path, &Icon::Plus.geometry().path));
    }

    #[test]
    fn filled_icon_paths_are_closed_at_parse_time() {
        let geometry = Icon::named("add-circle-filled").geometry();
        assert!(geometry.filled);
        assert!(
            matches!(geometry.path.elements().last(), Some(&PathEl::ClosePath)),
            "填充型图标应在解析期闭合，绘制期用 closed = false 直接填充"
        );
    }

    #[test]
    fn every_builtin_icon_uses_a_tdesign_path() {
        for icon in Icon::ALL {
            let name = icon.tdesign_name();
            assert!(
                Icon::from_tdesign_name(name).is_some(),
                "{icon:?} 映射的 TDesign 图标 {name} 不存在"
            );
            assert_eq!(icon.geometry(), Icon::named(name).geometry());
        }
    }

    #[test]
    fn tdesign_named_icons_resolve_and_fall_back_to_plus() {
        assert!(Icon::tdesign_count() > 2000);
        for name in ["check", "add-circle-filled", "poweroff", "terminal"] {
            let geometry = Icon::named(name).geometry();
            assert!(!geometry.path.elements().is_empty(), "{name} 路径为空");
            if geometry.filled {
                assert_eq!(geometry.stroke_width, 0.0, "{name} 是填充型");
            } else {
                assert!(geometry.stroke_width > 0.0, "{name} 是描边型");
            }
        }
        assert_eq!(
            Icon::from_tdesign_name("add-circle-filled"),
            Some(Icon::Named("add-circle-filled"))
        );
        assert_eq!(Icon::from_tdesign_name("definitely-not-an-icon"), None);
        assert_eq!(
            Icon::named("definitely-not-an-icon").geometry(),
            Icon::Plus.geometry(),
            "未知名字必须安全退化"
        );
    }

    #[test]
    fn tdesign_table_paths_all_parse() {
        for entry in tdesign_icons::ICONS {
            let path = BezPath::from_svg(tdesign_icons::path(entry))
                .unwrap_or_else(|err| panic!("图标 {} 的 SVG 路径无法解析：{err}", entry.name));
            assert!(!path.elements().is_empty(), "图标 {} 路径为空", entry.name);
        }
    }

    #[test]
    fn icon_paths_are_non_empty_and_normalized() {
        for icon in Icon::ALL {
            let geometry = icon.geometry();
            assert!(
                geometry.stroke_width > 0.0 || geometry.filled,
                "{icon:?} 既无描边也无填充"
            );
            let points: Vec<_> = geometry
                .path
                .elements()
                .iter()
                .filter_map(|node| match node {
                    PathEl::MoveTo(point) | PathEl::LineTo(point) => Some(*point),
                    _ => None,
                })
                .collect();
            assert!(!points.is_empty());
            assert!(
                points
                    .iter()
                    .all(|p| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y)),
                "{icon:?} 的控制点越界"
            );
        }
    }
}
