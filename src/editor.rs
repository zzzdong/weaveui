//! 文本编辑底座：包装 parley 的 `PlainEditor<Color>`，对外只暴露纯值 API。
//!
//! 这一层是「单一 parley 底座」的编辑侧（见 `docs/WIDGET-DOM.md`）：
//! - 只依赖 `text`（排版 IR / 共享上下文 / `FontSpec`）与 `geom`，不依赖 `dom`，无依赖环；
//! - 编辑器状态随实体跨帧保留（`dom::state::InputState` 直接持有 [`TextEditor`]），不回到 Runtime 集中式状态机；
//! - 所有 parley 操作走 `text::with_parley_context`，与静态 `TextEngine` 共用同一份字体/排版上下文；
//! - 编辑几何（光标 / 选区 / IME 区域）与字形绘制同源：编辑器持有的 `parley::Layout<Color>`
//!   经 `text::layout_from_parley` 转成场景可绘制的 `TextLayout`，不再按前缀逐个整形。
//!
//! 撤销 / 重做与视图滚动不属于 parley 编辑模型，留在 `dom::state::InputState`。

use std::cell::RefCell;
use std::sync::Arc;

use crate::geom::Color as VisColor;
use crate::geom::Size;
use crate::text::FontSpec;
use crate::text::parley::editing::{PlainEditor, PlainEditorDriver};
use crate::text::parley::style::{FontFamily, FontStyle as PStyle, FontWeight as PWeight, StyleProperty};
use crate::text::{FontStyle, FontWeight, TextStyle, with_parley_context};

/// 查询光标几何时使用的"光标宽度"。
///
/// parley 用它构造 `[插入点, 插入点 + 宽度]` 的盒子；本项目自己画 1px 竖线，
/// 所以只需要一个极小的宽度，插入点仍然取 `x0`。
const CARET_WIDTH: f32 = 1.0;

/// 点亮排版载荷用的中性色（绘制边界会覆写为有效色）。
const SHAPE_COLOR: VisColor = VisColor::BLACK;

/// 一个纯值的编辑快照：撤销 / 重做与业务上报用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSnapshot {
    /// 已提交文本（不含 IME 组合串）。
    pub value: Arc<str>,
    /// 光标字节偏移。
    pub caret: usize,
    /// 选区字节区间。
    pub selection: Option<(usize, usize)>,
}

/// 光标 / 选区 / 组合区在文本内容盒内的矩形（逻辑像素，已含滚动前坐标）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    /// 左。
    pub x0: f64,
    /// 上。
    pub y0: f64,
    /// 右。
    pub x1: f64,
    /// 下。
    pub y1: f64,
}

impl RectF {
    fn from_bbox(b: crate::text::parley::BoundingBox) -> Self {
        Self {
            x0: b.x0,
            y0: b.y0,
            x1: b.x1,
            y1: b.y1,
        }
    }
}

/// 文本编辑器。`PlainEditor<Color>` 是本类型的唯一文本真相。
#[derive(Clone, Debug)]
pub struct TextEditor {
    inner: PlainEditor<VisColor>,
    font: FontSpec,
    /// 排版换行宽度；`None` = 不换行（单行输入框）。
    width: Option<f64>,
    /// parley 布局 → 自包含 IR 的缓存。
    ///
    /// 只有两处会改 parley 状态：`drive()`（所有编辑操作的唯一入口）与 `set_text()`；
    /// 两者都清空缓存。绘制期因此不必每帧重建整份 IR（含全部 glyph）。
    layout_cache: RefCell<Option<Arc<crate::text::TextLayout>>>,
}

impl TextEditor {
    /// 用字体与初值建编辑器。
    #[must_use]
    pub fn new(font: &FontSpec, initial: &str, width: Option<f64>) -> Self {
        let mut editor = PlainEditor::new(font.size as f32);
        editor.set_text(initial);
        editor.set_width(width.map(|w| w as f32));
        let mut this = Self {
            inner: editor,
            font: font.clone(),
            width,
            layout_cache: RefCell::new(None),
        };
        this.apply_style();
        this
    }

    /// 改字体；字体没变时不做任何排版工作。
    ///
    /// 换行宽度**不在这里设置**：它属于布局几何（内容盒宽度），唯一写入点是布局写回
    /// （[`Self::set_wrap_width`]）。声明层只知道"声明的宽度"，拿它当换行宽度会在
    /// `width: auto`（被 stretch 撑满）时给出一个假值。
    pub fn set_font(&mut self, font: &FontSpec) {
        if self.font == *font {
            return;
        }
        self.font = font.clone();
        self.apply_style();
    }

    /// 把 `FontSpec` 映射到 parley 编辑器的样式表（颜色是中性色，绘制期覆写）。
    ///
    /// 每次都**清空后整体重写**：`StyleSet` 是键值表，只 insert 会让"改回默认值"
    /// （例如行高从 `Some(22)` 变 `None`、字体族清空）残留上一份属性。
    fn apply_style(&mut self) {
        let font = self.font.clone();
        self.drive(|d| {
            let styles = d.editor.edit_styles();
            styles.clear();
            styles.insert(StyleProperty::FontSize(font.size as f32));
            styles.insert(StyleProperty::Brush(SHAPE_COLOR));
            styles.insert(StyleProperty::FontWeight(PWeight::new(font.weight as f32)));
            styles.insert(StyleProperty::FontStyle(if font.italic {
                PStyle::Italic
            } else {
                PStyle::Normal
            }));
            if let Some(family) = font.family.as_deref() {
                styles.insert(StyleProperty::FontFamily(FontFamily::named(family).into_owned()));
            }
            // 行高与静态测量共用同一处换算（`text::line_height_property`）：
            // 少了这一步，"按 22px 居中"的布局盒里画的却是 16px 的行高，文字必然偏上。
            if let Some(line_height) = font.line_height {
                styles.insert(StyleProperty::LineHeight(crate::text::line_height_property(
                    line_height,
                    font.size,
                )));
            }
            d.refresh_layout();
        });
    }

    /// 借用 driver（唯一的 parley 变更入口）。
    ///
    /// 任何经由此处的操作都可能改变排版，因此无条件作废 IR 缓存——宁可多重建一次，
    /// 也不要画出与编辑器状态不一致的字形。
    fn drive<R>(&mut self, f: impl FnOnce(&mut PlainEditorDriver<'_, VisColor>) -> R) -> R {
        *self.layout_cache.get_mut() = None;
        with_parley_context(|fc, lc| f(&mut self.inner.driver(fc, lc)))
    }

    /// 已提交文本（组合串提交前不属于它）。
    #[must_use]
    pub fn text(&self) -> String {
        self.inner.text().to_string()
    }

    /// 文本字节数（含组合串；布局与光标定位都用原始缓冲口径）。
    #[must_use]
    pub fn raw_len(&self) -> usize {
        self.inner.raw_text().len()
    }

    /// 是否为空（不含组合串）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.text().chars().next().is_none()
    }

    /// 纯值快照。
    #[must_use]
    pub fn snapshot(&self) -> EditorSnapshot {
        let sel = self.inner.raw_selection();
        let range = sel.text_range();
        EditorSnapshot {
            value: Arc::from(self.text().as_str()),
            caret: sel.focus().index(),
            selection: (range.start != range.end).then_some((range.start, range.end)),
        }
    }

    /// 用快照覆盖文本与选区。
    pub fn restore(&mut self, snapshot: &EditorSnapshot) {
        // 走 set_text 而不是直接改 parley：它会在 drive 内同步刷新排版，
        // 否则 layout() 的"布局必须最新"不变式只能靠后续驱动方法碰巧兜底。
        self.set_text(&snapshot.value);
        if let Some((start, end)) = snapshot.selection {
            self.drive(|d| d.select_byte_range(start, end));
        } else {
            self.drive(|d| d.move_to_byte(snapshot.caret));
        }
    }

    /// 整体替换文本（声明初值 / 撤销恢复）。
    pub fn set_text(&mut self, text: &str) {
        self.inner.set_text(text);
        // 程序化改文本同样要刷新 parley 排版：`layout()` 的前提是"布局必须是最新"。
        let width = self.width.map(|value| value.max(0.0) as f32);
        self.drive(|d| {
            d.editor.set_width(width);
            d.refresh_layout();
        });
    }

    /// 插入或替换选区。
    pub fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.drive(|d| d.insert_or_replace_selection(text));
    }

    /// 删除当前选区（无选区时无操作）。
    pub fn delete_selection(&mut self) {
        if self.inner.selected_text().is_some() {
            self.drive(|d| d.delete_selection());
        }
    }

    /// 退格（无选区时删一个字素簇）。
    pub fn backspace(&mut self) {
        self.drive(|d| d.backdelete());
    }

    /// 向前删除。
    pub fn delete_forward(&mut self) {
        self.drive(|d| d.delete());
    }

    /// 左移一个字素簇。
    pub fn move_left(&mut self, extend: bool) {
        self.drive(|d| {
            if extend {
                d.select_left();
            } else {
                d.move_left();
            }
        });
    }

    /// 右移一个字素簇。
    pub fn move_right(&mut self, extend: bool) {
        self.drive(|d| {
            if extend {
                d.select_right();
            } else {
                d.move_right();
            }
        });
    }

    /// 移到文本首 / 尾。
    pub fn move_to_edge(&mut self, end: bool, extend: bool) {
        self.drive(|d| match (end, extend) {
            (false, false) => d.move_to_text_start(),
            (false, true) => d.select_to_text_start(),
            (true, false) => d.move_to_text_end(),
            (true, true) => d.select_to_text_end(),
        });
    }

    /// 移到**行**首 / 行尾（单行时等价于文本首尾；多行时停在当前行）。
    pub fn move_to_line_edge(&mut self, end: bool, extend: bool) {
        self.drive(|d| match (end, extend) {
            (false, false) => d.move_to_line_start(),
            (false, true) => d.select_to_line_start(),
            (true, false) => d.move_to_line_end(),
            (true, true) => d.select_to_line_end(),
        });
    }

    /// 按词移动（`extend` = 扩选）。
    pub fn move_word(&mut self, right: bool, extend: bool) {
        self.drive(|d| match (right, extend) {
            (false, false) => d.move_word_left(),
            (false, true) => d.select_word_left(),
            (true, false) => d.move_word_right(),
            (true, true) => d.select_word_right(),
        });
    }

    /// 删除光标前的一个词（Ctrl+Backspace）。
    pub fn delete_word_backward(&mut self) {
        self.drive(|d| d.delete_word());
    }

    /// 删除光标后的一个词（Ctrl+Delete）：有选区先删选区，否则先扩选一个词再删。
    pub fn delete_word_forward(&mut self) {
        self.drive(|d| {
            if d.editor.selected_text().is_some() {
                d.delete_selection();
            } else {
                d.select_word_right();
                d.delete_selection();
            }
        });
    }

    /// 全选。
    pub fn select_all(&mut self) {
        self.drive(|d| d.select_all());
    }

    /// 选中一点上的词。
    pub fn select_word_at_point(&mut self, x: f64, y: f64) {
        self.drive(|d| d.select_word_at_point(x as f32, y as f32));
    }

    /// 全不选（折叠到光标）。
    pub fn collapse_selection(&mut self) {
        self.drive(|d| d.collapse_selection());
    }

    /// 把光标移到一点（点击定位）。
    pub fn move_to_point(&mut self, x: f64, y: f64) {
        self.drive(|d| d.move_to_point(x as f32, y as f32));
    }

    /// 内容局部坐标处最接近的字素边界字节偏移（点击定位，交给 parley 命中）。
    #[must_use]
    pub fn caret_offset_at_point(&mut self, x: f64, y: f64) -> usize {
        let mut caret = 0;
        self.drive(|d| {
            d.move_to_point(x as f32, y as f32);
            caret = d.editor.raw_selection().focus().index();
        });
        caret
    }

    /// 设置换行宽度；`None` 为单行不换行。宽度没变时不触发布局刷新。
    pub fn set_wrap_width(&mut self, width: Option<f64>) {
        if self.width == width {
            return;
        }
        self.width = width;
        let width = width.map(|value| value.max(0.0) as f32);
        self.drive(|d| {
            d.editor.set_width(width);
            d.refresh_layout();
        });
    }

    /// 当前换行宽度。
    #[must_use]
    pub fn wrap_width(&self) -> Option<f64> {
        self.width
    }

    /// 把光标折叠到字节偏移处（单击定位）；非字符边界忽略。
    pub fn select_byte_at(&mut self, offset: usize) {
        self.drive(|d| d.move_to_byte(offset));
    }

    /// 把选区活动端扩到字节偏移处（拖动扩选）。
    pub fn extend_to_byte(&mut self, offset: usize) {
        self.drive(|d| d.extend_selection_to_byte(offset));
    }

    /// 选中一个字节区间（测试与撤销恢复用）。
    pub fn select_range(&mut self, start: usize, end: usize) {
        self.drive(|d| d.select_byte_range(start, end));
    }

    /// 选中字节偏移所在的词（双击选词）。先把光标放到该偏移取局部坐标，再交给 parley 选词。
    pub fn select_word_at_offset(&mut self, offset: usize) {
        let len = self.raw_len();
        let offset = offset.min(len);
        self.drive(|d| d.select_byte_range(offset, offset));
        let (x, y) = self.caret_rect().map_or((0.0, 0.0), |r| (r.x0, (r.y0 + r.y1) * 0.5));
        self.drive(|d| d.select_word_at_point(x as f32, y as f32));
    }

    /// 选区文本（组合中不返回）。
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        self.inner.selected_text().map(str::to_owned)
    }

    /// 正在 IME 组合。
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.inner.is_composing()
    }

    /// 开始 / 更新 IME 组合串。
    pub fn set_compose(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        if text.is_empty() {
            self.clear_compose();
            return;
        }
        self.drive(|d| d.set_compose(text, cursor));
    }

    /// 取消 IME 组合（丢弃草稿）。
    pub fn clear_compose(&mut self) {
        self.drive(|d| d.clear_compose());
    }

    /// 结束组合但保留草稿文本（parley `finish_compose`：清下划线、光标移到组合起点）。
    pub fn finish_compose(&mut self) {
        self.drive(|d| d.finish_compose());
    }

    /// 提交 IME 组合串：用 `text` 替换草稿区间，并正确清除下划线样式。
    ///
    /// 直接 `insert` 会在组合未结束时留下指向旧草稿字节区间的下划线 style run，
    /// 新文本字节数变化后会踩到非字符边界（parley builder 断言）。必须先
    /// `finish_compose` 清掉 compose 区间，再选中原草稿区间替换。
    pub fn commit_compose(&mut self, text: &str) {
        let range = self.inner.raw_compose().clone();
        if let Some(range) = range {
            self.drive(|d| {
                d.finish_compose();
                d.select_byte_range(range.start, range.end);
                d.insert_or_replace_selection(text);
            });
        } else {
            self.insert(text);
        }
    }

    /// 可打印键隐式提交：保留草稿文本，把光标放到草稿末尾，再插入键入的字符。
    pub fn implicit_commit(&mut self, text: &str) {
        let compose_end = self.inner.raw_compose().as_ref().map(|r| r.end);
        if let Some(end) = compose_end {
            self.drive(|d| {
                d.finish_compose();
                d.move_to_byte(end);
                d.insert_or_replace_selection(text);
            });
        } else {
            self.insert(text);
        }
    }

    /// 光标的 `x` 坐标（文本布局局部坐标；用于滚动滚入视野）。
    ///
    /// 取 [`Self::caret_rect`] 的左缘，与绘制使用同一份几何。
    ///
    /// `cursor_geometry(width)` 返回 `[插入点, 插入点 + width]` 的盒子，**插入点是 x0**
    /// （取中点会把光标推到半个字符宽之后）。对齐方式可能让文本首字的插入点非零，
    /// 这里不能强行归零，否则右对齐 / 居中输入框会把光标滚出视野。
    #[must_use]
    pub fn caret_x(&self) -> f64 {
        self.caret_rect().map_or(0.0, |r| r.x0)
    }

    /// 光标矩形（文本布局局部坐标）。`x0` 是插入点，`y0..y1` 是行盒高度。
    ///
    /// 坐标系是**布局空间**（原点 = 文本布局左上角）：绘制方需要自己加上内容盒原点
    /// 与滚动偏移；宽度由 [`CARET_WIDTH`] 决定，高度来自行盒。
    #[must_use]
    pub fn caret_rect(&self) -> Option<RectF> {
        self.inner.cursor_geometry(CARET_WIDTH).map(RectF::from_bbox)
    }

    /// 这一轮是否应当绘制光标。
    ///
    /// parley 会在 IME 组合期（没有给出组合光标位置时）主动要求隐藏光标；闪烁相位是
    /// 渲染层的另一路信号，两者是**与**关系。直接判断 `caret_rect().is_none()` 语义更弱
    /// （它只在 `show_cursor` 为假时返回 `None`），所以按 parley 的建议单独暴露可见性。
    #[must_use]
    pub fn cursor_visible(&self) -> bool {
        self.inner.is_cursor_visible()
    }

    /// 选区矩形列表（文本布局局部坐标）。
    #[must_use]
    pub fn selection_rects(&self) -> Vec<RectF> {
        self.inner
            .selection_geometry()
            .into_iter()
            .map(|(b, _)| RectF::from_bbox(b))
            .collect()
    }

    /// IME 候选窗建议区域（文本布局局部坐标）。
    #[must_use]
    pub fn ime_area(&self) -> RectF {
        RectF::from_bbox(self.inner.ime_cursor_area())
    }

    /// 排版载荷（自包含 IR，供场景绘制复用同一份字形布局）。
    ///
    /// 所有编辑操作都会刷新 parley 布局；IR 只在第一次取用时构建，之后命中缓存。
    /// 缓存由 `drive()` / `set_text()` 作废——它们是 parley 状态的唯一变更入口。
    #[must_use]
    pub fn layout(&self) -> Arc<crate::text::TextLayout> {
        if let Some(cached) = self.layout_cache.borrow().as_ref() {
            return Arc::clone(cached);
        }
        let raw = self.inner.raw_text();
        let style = self.shape_style();
        let parley = self.inner.try_layout().expect("编辑器布局必须是最新：编辑操作后未刷新");
        let layout = crate::text::layout_from_parley(parley, raw, &style);
        *self.layout_cache.borrow_mut() = Some(Arc::clone(&layout));
        layout
    }

    /// 排版尺寸。
    #[must_use]
    pub fn measure(&self) -> Size {
        let layout = self.layout();
        Size::new(layout.width, layout.height)
    }

    fn shape_style(&self) -> TextStyle {
        let mut style = TextStyle::new(SHAPE_COLOR, self.font.size, "sans-serif");
        if let Some(family) = self.font.family.as_deref() {
            style.font_family = family.to_owned();
        }
        style.font_weight = FontWeight::from_value(f32::from(self.font.weight));
        if self.font.italic {
            style.font_style = FontStyle::Italic;
        }
        style.line_height = self.font.line_height;
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(initial: &str) -> TextEditor {
        TextEditor::new(&FontSpec::default(), initial, None)
    }

    #[test]
    fn layout_is_cached_until_the_next_edit() {
        let mut e = editor("cache");
        let first = e.layout();
        let second = e.layout();
        assert!(Arc::ptr_eq(&first, &second), "重复取排版必须命中缓存，不能每帧重建 IR");

        e.insert("X");
        let after = e.layout();
        assert!(!Arc::ptr_eq(&first, &after), "编辑必须作废缓存");
        assert_eq!(after.lines.len(), first.lines.len().max(1));
    }

    #[test]
    fn insertion_replaces_the_selection() {
        let mut e = editor("abcd");
        e.select_range(1, 3);
        e.insert("X");
        assert_eq!(e.text(), "aXd");
        assert_eq!(e.snapshot().selection, None);
    }

    #[test]
    fn grapheme_backdelete_does_not_split_a_cluster() {
        let mut e = editor("a👨‍👩‍👧b");
        e.move_to_edge(true, false);
        e.backspace();
        assert_eq!(e.text(), "a👨‍👩‍👧");
        e.backspace();
        assert_eq!(e.text(), "a");
    }

    #[test]
    fn ime_commit_replaces_preedit_and_clears_compose() {
        let mut e = editor("");
        e.set_compose("ni", Some((0, 2)));
        assert!(e.is_composing());
        e.commit_compose("你");
        assert!(!e.is_composing());
        assert_eq!(e.text(), "你");
        assert!(e.layout().width > 0.0);
    }

    #[test]
    fn implicit_commit_keeps_preedit_and_appends_the_key() {
        let mut e = editor("");
        e.set_compose("ni", None);
        e.implicit_commit("x");
        assert!(!e.is_composing());
        assert_eq!(e.text(), "nix");
    }

    #[test]
    fn editor_layout_honours_the_declared_line_height() {
        // 编辑器与静态测量必须得到同一行高：否则"按 22px 居中"的盒子里画的是 16px 的行，
        // 文字会整体偏上，光标也不在内容盒中间。
        let font = FontSpec {
            size: 14.0,
            line_height: Some(22.0),
            ..FontSpec::default()
        };
        let editor = TextEditor::new(&font, "Hello", None);
        assert_eq!(editor.layout().height, 22.0, "编辑器排版必须采用 FontSpec 的行高");
        let caret = editor.caret_rect().expect("有光标几何");
        assert!(
            (caret.y1 - caret.y0 - 22.0).abs() <= 0.5,
            "光标高度应等于行盒高度：{caret:?}"
        );
    }

    #[test]
    fn caret_visibility_combines_the_blink_phase_with_parley() {
        let mut e = editor("hello");
        assert!(e.cursor_visible(), "普通编辑态由渲染层闪烁相位决定");

        // IME 没给出组合光标位置时，parley 要求隐藏光标（否则会和组合串的光标重叠）。
        e.set_compose("ni", None);
        assert!(!e.cursor_visible(), "组合期未给光标位置时必须隐藏");
        assert!(e.caret_rect().is_none(), "隐藏时光标几何也不应可用");

        e.set_compose("ni", Some((0, 2)));
        assert!(e.cursor_visible(), "给了组合光标位置后恢复显示");

        e.clear_compose();
        assert!(e.cursor_visible());
    }

    #[test]
    fn caret_geometry_reports_the_insertion_point() {
        let mut e = editor("hello");
        let start = e.caret_rect().expect("行首也有几何");
        assert_eq!(start.x0, 0.0, "行首插入点必须在布局原点");

        e.move_to_edge(true, false);
        let end = e.caret_rect().expect("行尾也有几何");
        assert_eq!(end.x0, e.caret_x());
        assert!(
            (end.x0 - e.layout().width).abs() <= 2.0,
            "行尾插入点应贴近文本宽度：caret={} width={}",
            end.x0,
            e.layout().width
        );
    }

    #[test]
    fn empty_editor_has_caret_geometry() {
        let editor = editor("");
        let rect = editor.caret_rect().expect("空文本也应有光标几何");
        assert!(rect.x1 >= rect.x0);
        assert!(rect.y1 > rect.y0, "空行也要给出可用行高：{rect:?}");
    }

    #[test]
    fn multiline_hit_test_uses_the_pointed_line() {
        let font = FontSpec::default();
        let mut editor = TextEditor::new(&font, "alpha\nbeta", Some(100.0));
        let first_lines = editor.layout().lines.len();
        assert!(first_lines >= 2, "多行文本应产生多行布局");

        let beta_start = "alpha\n".len();
        let layout = editor.layout();
        let second = &layout.lines[1];
        let y = second.bounds.min_y() + second.bounds.height() / 2.0;
        let offset = editor.caret_offset_at_point(0.0, y);
        assert!(offset >= beta_start, "点击第二行应落在 beta 上：{offset}");
    }

    #[test]
    fn caret_at_start_is_zero_and_geometry_is_available() {
        let mut e = editor("hello");
        assert_eq!(e.caret_x(), 0.0);
        e.move_to_edge(true, false);
        assert!(e.caret_x() > 0.0);
        assert!(e.caret_rect().is_some());
        assert!(e.measure().width > 0.0);
    }
}
